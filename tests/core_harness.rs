use noteva::core::autocomplete::{build_suggestions, detect_trigger, SlashAction, TriggerKind};
use noteva::core::markdown::{
    collect_tags_from_text, parse_document, parse_frontmatter, parse_inline_rich,
    toggle_task_line, tokenize_code_line, Block, CalloutKind, CodeTokenKind, PropValue, SpanStyle,
};
use noteva::core::vault::{NoteKind, Vault};
use noteva::ui::flow_mode::{auto_organize_entry, join_separator, FlowState};
use noteva::core::config::FlowFeedbackStyle;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn temp_vault(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("noteva_harness_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn document_bundling_keeps_originals_and_survives_rename_and_missing_refs() {
    let dir = temp_vault("bundling");
    let mut v = Vault::open(dir.clone());

    let d1 = v.create_typed_note(NoteKind::Document, "Alpha Spec", false).unwrap();
    let d2 = v.create_typed_note(NoteKind::Document, "Beta Notes", false).unwrap();
    let d3 = v.create_typed_note(NoteKind::Document, "Gamma Summary", false).unwrap();
    v.save_note_with_keys(&d1, "# Alpha Spec\nContent A", &HashMap::new()).unwrap();
    v.save_note_with_keys(&d2, "# Beta Notes\nContent B", &HashMap::new()).unwrap();
    v.save_note_with_keys(&d3, "# Gamma Summary\nContent C", &HashMap::new()).unwrap();

    // Create a collection book from selected documents without moving or duplicating originals.
    let (slug, first) = v.create_book_from_docs("Research Bundle", &[d1.clone(), d2.clone()]).unwrap();
    assert_eq!(first, Some(d1.clone()));
    assert!(d1.is_file() && d2.is_file());

    v.reload();
    let items = v.book_items(&slug);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].path, d1);
    assert_eq!(items[1].path, d2);

    // Neighbor traversal spans bundled docs sequentially.
    let (p0, n0) = v.chapter_neighbors_in_book(&d1, Some(&slug));
    assert_eq!(p0, None);
    assert_eq!(n0, Some(d2.clone()));

    // Adding a duplicate ref must be idempotent; adding a third appends in order.
    assert!(!v.add_doc_ref_to_book(&slug, &d1).unwrap());
    assert!(v.add_doc_ref_to_book(&slug, &d3).unwrap());
    v.reload();
    assert_eq!(v.book_items(&slug).len(), 3);

    // Renaming a bundled document keeps its book reference alive.
    let d2_renamed = v.rename_note(&d2, "Beta Revised", &HashMap::new()).unwrap();
    let items_after_rename = v.book_items(&slug);
    assert_eq!(items_after_rename.len(), 3);
    assert_eq!(items_after_rename[1].path, d2_renamed);

    // Removing a ref unlinks it from the book while keeping the file on disk.
    assert!(v.remove_doc_ref_from_book(&slug, &d3).unwrap());
    v.reload();
    assert_eq!(v.book_items(&slug).len(), 2);
    assert!(d3.is_file());

    // Missing/trashed doc ref is tolerated safely during reload and listing.
    v.trash_note(&d1).unwrap();
    v.reload();
    assert_eq!(v.book_items(&slug).len(), 1);
    assert_eq!(v.book_items(&slug)[0].path, d2_renamed);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn markdown_parser_covers_properties_callouts_tables_code_diagrams_and_unicode() {
    let md = "\
---
title: \"System Design\"
created: 2026-12-25
draft: false
revision: 3
tags: [core, desktop/win32]
---
# Heading One
## Heading Two

> [!WARNING] Check Paths
> Always use **atomic** writes for `.md` files and see [[spec-one|Spec]].

| Layer | Role | Status |
| :--- | :---: | ---: |
| Core | Vault | `Done` |
| UI | Render | ==Active== |

```rust
// Comment line
pub fn run() -> usize { 42 }
```

```mermaid
graph TD
A[Draft] --> B[Parse]
B --> C[Display]
```

- [ ] Task one #todo
- [x] Task two

Plain {color:teal}accented{/color} text with ~~strike~~.
";
    let (props, body, offset) = parse_frontmatter(md);
    assert_eq!(props.len(), 5);
    assert!(matches!(props[2].value, PropValue::Bool(false)));
    assert!(matches!(props[3].value, PropValue::Number(ref n) if n == "3"));
    assert!(props[4].is_tags);
    assert!(offset >= 6);
    assert!(body.starts_with("# Heading One"));

    let blocks = parse_document(md);
    assert!(blocks.iter().any(|b| matches!(b, Block::Callout { kind: CalloutKind::Warning, .. })));
    assert!(blocks.iter().any(|b| matches!(b, Block::Table { headers, rows, .. } if headers.len() == 3 && rows.len() == 2)));
    assert!(blocks.iter().any(|b| matches!(b, Block::CodeBlock { lang, .. } if lang == "rust")));
    assert!(blocks.iter().any(|b| matches!(b, Block::Diagram { nodes, edges, .. } if nodes.len() == 3 && edges.len() == 2)));

    let toks = tokenize_code_line("pub fn run() -> usize { 42 }", "rust");
    assert!(toks.iter().any(|(w, k)| w == "pub" && *k == CodeTokenKind::Keyword));
    assert!(toks.iter().any(|(w, k)| w == "42" && *k == CodeTokenKind::Number));

    let tags = collect_tags_from_text(md);
    assert!(tags.contains(&"core".to_string()));
    assert!(tags.contains(&"desktop/win32".to_string()));
    assert!(tags.contains(&"todo".to_string()));

    let rich = parse_inline_rich("See {color:teal}accented{/color} ~~strike~~ `code` [[a|A]] #tag");
    assert!(rich.spans.iter().any(|s| matches!(s.style, SpanStyle::Color(ref c) if c == "teal")));
    assert!(rich.spans.iter().any(|s| s.style == SpanStyle::Strike));
    assert!(rich.spans.iter().any(|s| s.style == SpanStyle::Code));
    assert!(rich.spans.iter().any(|s| matches!(s.style, SpanStyle::Link { ref target } if target == "a")));

    // Toggle task line with frontmatter offset preserved.
    let task_line = md.lines().position(|l| l.starts_with("- [ ] Task one")).unwrap();
    let flipped = toggle_task_line(md, task_line).unwrap();
    assert!(flipped.contains("- [x] Task one #todo"));
}

#[test]
fn autocomplete_triggers_and_ranking_work_across_all_modes() {
    let tags = vec!["architecture".to_string(), "writing".to_string(), "work/notes".to_string()];
    let notes = vec![("Chapter One".to_string(), "01-chapter".to_string()), ("Design Spec".to_string(), "design-spec".to_string())];
    let atts = vec!["diagram.png".to_string(), "shot-01.jpg".to_string()];

    let s_trig = detect_trigger("hello /tbl", 10).unwrap();
    assert_eq!(s_trig.kind, TriggerKind::Slash);
    let s_items = build_suggestions(&s_trig, &tags, &notes, &atts);
    assert!(!s_items.is_empty() && s_items[0].action == SlashAction::InsertText);

    let t_trig = detect_trigger("note #ar", 8).unwrap();
    assert_eq!(t_trig.kind, TriggerKind::Tag);
    let t_items = build_suggestions(&t_trig, &tags, &notes, &atts);
    assert_eq!(t_items[0].replacement, "#architecture ");

    let l_trig = detect_trigger("see [[des", 9).unwrap();
    assert_eq!(l_trig.kind, TriggerKind::WikiLink);
    let l_items = build_suggestions(&l_trig, &tags, &notes, &atts);
    assert_eq!(l_items[0].replacement, "[[design-spec]]");

    let i_trig = detect_trigger("![[dia", 6).unwrap();
    assert_eq!(i_trig.kind, TriggerKind::ImageEmbed);
    let i_items = build_suggestions(&i_trig, &tags, &notes, &atts);
    assert_eq!(i_items[0].replacement, "![[diagram.png]]");
}

#[test]
fn chat_mode_organizes_cleanly_debounces_quotes_and_keeps_buffer_isolated() {
    assert_eq!(auto_organize_entry("todo: review layout"), "- [ ] Review layout");
    assert_eq!(auto_organize_entry("q: what changed"), "**Q:** What changed");
    assert_eq!(auto_organize_entry("a: root layout parser"), "**A:** Root layout parser");
    assert_eq!(auto_organize_entry("note: keep wording exact"), "> [!NOTE] Note\n> Keep wording exact");
    assert_eq!(join_separator("- [ ] one", "- [ ] two"), "\n");
    assert_eq!(join_separator("Line one.", "Line two."), "\n\n");

    // Rapid Enter triggers must debounce quote swaps so cues never flicker or overlap.
    let mut flow = FlowState::default();
    flow.start_feedback(FlowFeedbackStyle::Quotes);
    let q1 = flow.quote_text;
    assert!(!q1.is_empty());
    flow.start_feedback(FlowFeedbackStyle::Quotes);
    assert_eq!(flow.quote_text, q1);

    flow.quote_started = Some(Instant::now() - Duration::from_secs(3));
    flow.start_feedback(FlowFeedbackStyle::Quotes);
    assert_ne!(flow.quote_text, q1);

    // Clearing runtime leaves zero residual state.
    flow.clear_runtime();
    assert!(flow.thinking_started.is_none());
    assert!(flow.quote_started.is_none());
    assert!(flow.quote_text.is_empty());
}

#[test]
fn external_folders_auto_detect_markdown_and_skip_hidden_dirs() {
    let dir = temp_vault("ext_main");
    let ext = temp_vault("ext_linked");
    fs::create_dir_all(ext.join("sub")).unwrap();
    fs::create_dir_all(ext.join(".hidden")).unwrap();
    let ext_file = ext.join("sub").join("outside-note.md");
    fs::write(&ext_file, "# Outside Note\nReadable anywhere.").unwrap();
    fs::write(ext.join(".hidden").join("ignored.md"), "# Hidden").unwrap();

    let mut v = Vault::open(dir.clone());
    v.set_external_folders(&[ext.clone()], &HashMap::new());

    let found = v.notes.iter().find(|n| n.path == ext_file).expect("external note loaded");
    assert!(found.external);
    assert!(!found.encrypted);
    assert!(v.notes.iter().all(|n| !n.title.eq_ignore_ascii_case("Hidden")));

    v.save_note_with_keys(&ext_file, "# Outside Note\nEdited cleanly.", &HashMap::new()).unwrap();
    assert_eq!(fs::read_to_string(&ext_file).unwrap(), "# Outside Note\nEdited cleanly.");

    // Disabling auto-detect hides external notes while keeping the folder configured.
    v.set_auto_detect_external(false, &HashMap::new());
    assert!(v.notes.iter().all(|n| !n.external));
    assert_eq!(v.external_folders.len(), 1);

    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&ext);
}

#[test]
fn toggle_note_done_uses_sidecar_without_polluting_markdown() {
    let dir = temp_vault("done_sidecar");
    let mut v = Vault::open(dir.clone());
    let doc = v.create_typed_note(NoteKind::Document, "Clean Draft", false).unwrap();
    v.save_note_with_keys(&doc, "# Clean Draft\nJust prose.", &HashMap::new()).unwrap();

    assert!(v.toggle_note_done(&doc, &HashMap::new()).unwrap());
    let raw_on = fs::read_to_string(&doc).unwrap();
    assert!(!raw_on.contains("noteva:done"), "done flag must never enter Markdown text");
    assert!(v.notes.iter().find(|n| n.path == doc).unwrap().done);

    assert!(!v.toggle_note_done(&doc, &HashMap::new()).unwrap());
    assert!(!v.notes.iter().find(|n| n.path == doc).unwrap().done);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn mermaid_parser_handles_lr_subgraphs_and_edge_labels() {
    let md = "\
```mermaid
flowchart LR
subgraph Phase1[\"Intake\"]
A[Note] -->|parse| B[AST]
end
B -->|render| C[Canvas]
```
";
    let blocks = parse_document(md);
    let Some(Block::Diagram { direction, nodes, edges, .. }) = blocks.into_iter().find(|b| matches!(b, Block::Diagram { .. })) else {
        panic!("expected Diagram block");
    };
    assert_eq!(direction, noteva::core::markdown::DiagramDir::LeftRight);
    assert_eq!(nodes.len(), 3);
    assert_eq!(nodes[0].group.as_deref(), Some("Intake"));
    assert_eq!(nodes[1].group.as_deref(), Some("Intake"));
    assert_eq!(nodes[2].group, None);
    assert_eq!(edges[0].label, "parse");
    assert_eq!(edges[1].label, "render");
}

#[test]
fn overlapping_and_mirrored_external_folders_never_duplicate_notes() {
    let parent = temp_vault("dedupe_parent");
    let vault_root = parent.join("vault");
    let mirror = parent.join("mirror");
    fs::create_dir_all(vault_root.join("documents")).unwrap();
    fs::create_dir_all(&mirror).unwrap();

    let orig = vault_root.join("documents").join("alpha.md");
    let copied = mirror.join("alpha.md");
    let body = "# Alpha\nIdentical content across vault and mirror.";
    fs::write(&orig, body).unwrap();
    fs::write(&copied, body).unwrap();
    let unique = mirror.join("beta.md");
    fs::write(&unique, "# Beta\nOnly inside external folder.").unwrap();

    let mut v = Vault::open(vault_root);
    // Linking both the parent folder (containing vault) and a mirror copy must yield zero duplicates.
    v.set_external_folders(&[parent.clone(), mirror], &HashMap::new());

    let alphas = v.notes.iter().filter(|n| n.title == "Alpha").count();
    let betas = v.notes.iter().filter(|n| n.title == "Beta").count();
    assert_eq!(alphas, 1, "expected Alpha once across vault + overlapping parent + mirror");
    assert_eq!(betas, 1, "expected unique external note Beta once");

    let _ = fs::remove_dir_all(&parent);
}

#[test]
fn graph_local_scope_groups_layout_and_clean_wikilinks() {
    use noteva::core::config::GraphGroup;
    use noteva::core::vault::extract_wikilinks;
    use noteva::ui::board_view::{compute_graph_layout, filter_graph_notes, graph_group_color_idx};
    use noteva::ui::state::GraphScope;

    let sample = "\
---
links: [[frontmatter-ignored]]
---
Use `[[inline-code-ignored]]` in prose.
```
[[fenced-ignored]]
```
Real link to [[01-beginnings|Beginnings]] and ![[shot.png]].
";
    let parsed_links = extract_wikilinks(sample);
    assert_eq!(parsed_links, vec!["01-beginnings".to_string()]);

    let dir = temp_vault("graph_local");
    let mut v = Vault::open(dir.clone());
    let a = v.create_typed_note(NoteKind::Document, "Center Note", false).unwrap();
    let b = v.create_typed_note(NoteKind::Document, "Outgoing Target", false).unwrap();
    let c = v.create_typed_note(NoteKind::Document, "Incoming Source", false).unwrap();
    let d = v.create_typed_note(NoteKind::Document, "Unrelated Island", false).unwrap();
    v.save_note_with_keys(&a, "# Center Note\nLinks to [[outgoing-target]] #rust", &HashMap::new()).unwrap();
    v.save_note_with_keys(&b, "# Outgoing Target\nLeaf note.", &HashMap::new()).unwrap();
    v.save_note_with_keys(&c, "# Incoming Source\nPoints to [[center-note]].", &HashMap::new()).unwrap();
    v.save_note_with_keys(&d, "# Unrelated Island\nStandalone.", &HashMap::new()).unwrap();
    v.reload();

    let local = filter_graph_notes(&v.notes, GraphScope::Local, Some(&a), "", true);
    let titles: Vec<&str> = local.iter().map(|n| n.title.as_str()).collect();
    assert!(titles.contains(&"Center Note"));
    assert!(titles.contains(&"Outgoing Target"));
    assert!(titles.contains(&"Incoming Source"));
    assert!(!titles.contains(&"Unrelated Island"));

    let groups = vec![
        GraphGroup { query: "tag:rust".into(), color_idx: 3 },
        GraphGroup { query: "path:documents".into(), color_idx: 4 },
        GraphGroup { query: "island".into(), color_idx: 2 },
    ];
    let n_a = v.notes.iter().find(|n| n.path == a).unwrap();
    let n_d = v.notes.iter().find(|n| n.path == d).unwrap();
    assert_eq!(graph_group_color_idx(n_a, &groups), Some(3));
    assert_eq!(graph_group_color_idx(n_d, &groups), Some(4));

    let edges: Vec<(usize, usize)> = (0..13).map(|i| (i, (i + 1) % 14)).collect();
    let p1 = compute_graph_layout(14, &edges, 400.0, 260.0, 340.0, 210.0, 135.0);
    let p2 = compute_graph_layout(14, &edges, 400.0, 260.0, 340.0, 210.0, 135.0);
    assert_eq!(p1, p2, "graph layout must be deterministic");
    let mut min_d = f32::MAX;
    for i in 0..p1.len() {
        for j in (i + 1)..p1.len() {
            let d = ((p1[i].0 - p1[j].0).powi(2) + (p1[i].1 - p1[j].1).powi(2)).sqrt();
            min_d = min_d.min(d);
        }
    }
    assert!(min_d >= 36.0, "expected spread-out 14-node layout, min_d={min_d}");

    let _ = fs::remove_dir_all(&dir);
}
