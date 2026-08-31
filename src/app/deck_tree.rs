//! Nested deck tree for the picker.
//!
//! AnkiConnect reports decks as a flat list of fully qualified `::`-separated
//! names whose due counts are already aggregates over subdecks. This module
//! rebuilds the hierarchy, drops branches with nothing due, and flattens the
//! retained nodes into the rows the picker draws.

use crate::anki::DeckStat;

/// One deck in the tree. `due` is `DeckStat::total()`, i.e. already the
/// aggregate over subdecks, so a parent row is meaningful on its own.
/// `new`/`learn`/`review` are the same aggregate, split into Anki's three
/// queues; a synthesized ancestor with no stat row of its own keeps zeros.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeckNode {
    pub leaf: String,
    pub path: String,
    pub due: u32,
    pub new: u32,
    pub learn: u32,
    pub review: u32,
    pub children: Vec<DeckNode>,
    pub expanded: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeckTree {
    roots: Vec<DeckNode>,
}

/// A flattened, currently visible deck row. Carries everything the picker needs
/// to draw and re-anchor selection without walking the tree again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeckRow {
    pub path: String,
    pub leaf: String,
    pub depth: usize,
    pub due: u32,
    pub new: u32,
    pub learn: u32,
    pub review: u32,
    pub has_children: bool,
    pub expanded: bool,
}

impl DeckTree {
    /// Builds the tree from a flat deck-stat list, synthesizing any ancestor
    /// that has no stat of its own and pruning every branch with nothing due.
    pub fn build(stats: &[DeckStat]) -> DeckTree {
        let mut roots: Vec<DeckNode> = Vec::new();
        for stat in stats {
            insert(&mut roots, &stat.name, stat);
        }
        prune(&mut roots);
        sort_level(&mut roots);
        DeckTree { roots }
    }

    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    /// Qualified names of the retained top-level decks, in display order.
    /// The picker queues exactly these for its synthetic "All due" entry.
    pub fn root_paths(&self) -> Vec<String> {
        self.roots.iter().map(|n| n.path.clone()).collect()
    }

    /// Pre-order flattening that descends only into expanded nodes.
    pub fn visible_rows(&self) -> Vec<DeckRow> {
        let mut rows = Vec::new();
        for root in &self.roots {
            push_rows(root, 0, &mut rows);
        }
        rows
    }

    /// Sets a node's expansion flag. Returns `true` only when the node exists
    /// and the flag actually changed, so callers can skip a re-flatten.
    pub fn set_expanded(&mut self, path: &str, expanded: bool) -> bool {
        match find_mut(&mut self.roots, path) {
            Some(node) if node.expanded != expanded => {
                node.expanded = expanded;
                true
            }
            _ => false,
        }
    }

    pub fn has_children(&self, path: &str) -> bool {
        find(&self.roots, path).is_some_and(|n| !n.children.is_empty())
    }

    /// Every expanded node's path, including collapsed-away descendants' own
    /// flags, so a rebuilt tree can be restored to the same shape. Returning to
    /// the picker refetches due counts, and re-collapsing the whole hierarchy
    /// would discard the reviewer's place in it.
    pub fn expanded_paths(&self) -> Vec<String> {
        let mut out = Vec::new();
        fn walk(nodes: &[DeckNode], out: &mut Vec<String>) {
            for node in nodes {
                if node.expanded {
                    out.push(node.path.clone());
                }
                walk(&node.children, out);
            }
        }
        walk(&self.roots, &mut out);
        out
    }
}

/// `parent_path("a::b::c") == Some("a::b")`; a single segment has no parent.
pub fn parent_path(path: &str) -> Option<&str> {
    path.rfind("::").map(|i| &path[..i])
}

fn insert(roots: &mut Vec<DeckNode>, name: &str, stat: &DeckStat) {
    let mut level = roots;
    let mut cursor = 0usize;
    let mut segments = name.split("::").peekable();
    while let Some(segment) = segments.next() {
        let end = cursor + segment.len();
        let path = &name[..end];
        cursor = end + "::".len();
        let idx = match level.iter().position(|n| n.leaf == segment) {
            Some(idx) => idx,
            None => {
                level.push(DeckNode {
                    leaf: segment.to_string(),
                    path: path.to_string(),
                    due: 0,
                    new: 0,
                    learn: 0,
                    review: 0,
                    children: Vec::new(),
                    expanded: false,
                });
                level.len() - 1
            }
        };
        if segments.peek().is_none() {
            level[idx].due = stat.total();
            level[idx].new = stat.new_count;
            level[idx].learn = stat.learn_count;
            level[idx].review = stat.review_count;
        }
        level = &mut level[idx].children;
    }
}

/// Keeps a node when it has due cards of its own or any kept descendant, so an
/// empty deck vanishes while a due-less ancestor of a due deck survives.
fn prune(nodes: &mut Vec<DeckNode>) {
    nodes.retain_mut(|node| {
        prune(&mut node.children);
        node.due > 0 || !node.children.is_empty()
    });
}

/// Lexicographic sibling order: the collection's numeric name prefixes
/// (`01 - THE BODY`) make plain `String::cmp` the correct display order.
fn sort_level(nodes: &mut [DeckNode]) {
    nodes.sort_by(|a, b| a.leaf.cmp(&b.leaf));
    for node in nodes {
        sort_level(&mut node.children);
    }
}

fn push_rows(node: &DeckNode, depth: usize, rows: &mut Vec<DeckRow>) {
    rows.push(DeckRow {
        path: node.path.clone(),
        leaf: node.leaf.clone(),
        depth,
        due: node.due,
        new: node.new,
        learn: node.learn,
        review: node.review,
        has_children: !node.children.is_empty(),
        expanded: node.expanded,
    });
    if node.expanded {
        for child in &node.children {
            push_rows(child, depth + 1, rows);
        }
    }
}

/// True when `path` continues below `prefix`, i.e. the search should descend.
fn is_ancestor(prefix: &str, path: &str) -> bool {
    path.len() > prefix.len()
        && path.starts_with(prefix)
        && path
            .get(prefix.len()..)
            .is_some_and(|rest| rest.starts_with("::"))
}

fn find<'a>(nodes: &'a [DeckNode], path: &str) -> Option<&'a DeckNode> {
    for node in nodes {
        if node.path == path {
            return Some(node);
        }
        if is_ancestor(&node.path, path) {
            return find(&node.children, path);
        }
    }
    None
}

fn find_mut<'a>(nodes: &'a mut [DeckNode], path: &str) -> Option<&'a mut DeckNode> {
    for node in nodes {
        if node.path == path {
            return Some(node);
        }
        if is_ancestor(&node.path, path) {
            return find_mut(&mut node.children, path);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stat(name: &str, due: u32) -> DeckStat {
        DeckStat {
            deck_id: 1,
            name: name.to_string(),
            new_count: due,
            learn_count: 0,
            review_count: 0,
        }
    }

    /// Mirrors the live collection: an empty `Default`, a fully-empty subtree,
    /// an aggregate root, a due-less ancestor, and a missing intermediate
    /// segment (`02 - SENSES` has no stat of its own).
    fn fixture() -> DeckTree {
        DeckTree::build(&[
            stat("Default", 0),
            stat("Word Skills", 45),
            stat("Word Skills::01 - THE BODY", 28),
            stat("Word Skills::01 - THE BODY::1.1 - Hands", 28),
            stat("Word Skills::02 - SENSES::2.2 - Taste", 12),
            stat("Word Skills::03 - MIND", 0),
            stat("Word Skills::03 - MIND::3.1 - Thinking", 5),
            stat("Rubik", 4),
            stat("JS", 0),
            stat("JS::Basics", 0),
        ])
    }

    fn paths(rows: &[DeckRow]) -> Vec<&str> {
        rows.iter().map(|r| r.path.as_str()).collect()
    }

    #[test]
    fn prunes_decks_with_nothing_due() {
        let tree = fixture();
        assert!(find(&tree.roots, "Default").is_none());
        assert!(find(&tree.roots, "JS").is_none());
        assert!(find(&tree.roots, "JS::Basics").is_none());
    }

    #[test]
    fn keeps_ancestor_of_a_due_descendant() {
        let tree = fixture();
        let mind = find(&tree.roots, "Word Skills::03 - MIND").expect("ancestor kept");
        assert_eq!(mind.due, 0);
        assert_eq!(mind.children.len(), 1);
        assert_eq!(mind.children[0].due, 5);
    }

    #[test]
    fn synthesizes_missing_intermediate_segment() {
        let tree = fixture();
        let senses = find(&tree.roots, "Word Skills::02 - SENSES").expect("segment synthesized");
        assert_eq!(senses.leaf, "02 - SENSES");
        assert_eq!(senses.due, 0);
        assert_eq!(
            senses
                .children
                .iter()
                .map(|c| c.path.as_str())
                .collect::<Vec<_>>(),
            vec!["Word Skills::02 - SENSES::2.2 - Taste"]
        );
    }

    #[test]
    fn sorts_siblings_lexicographically() {
        let tree = fixture();
        let word_skills = find(&tree.roots, "Word Skills").expect("root kept");
        assert_eq!(
            word_skills
                .children
                .iter()
                .map(|c| c.leaf.as_str())
                .collect::<Vec<_>>(),
            vec!["01 - THE BODY", "02 - SENSES", "03 - MIND"]
        );
    }

    #[test]
    fn root_paths_are_in_display_order() {
        assert_eq!(fixture().root_paths(), vec!["Rubik", "Word Skills"]);
        assert!(!fixture().is_empty());
        assert!(DeckTree::default().is_empty());
        assert!(DeckTree::build(&[stat("Default", 0)]).is_empty());
    }

    #[test]
    fn collapsed_view_shows_only_roots() {
        let tree = fixture();
        let rows = tree.visible_rows();
        assert_eq!(paths(&rows), vec!["Rubik", "Word Skills"]);
        assert_eq!(rows[0].depth, 0);
        assert!(!rows[0].has_children);
        assert!(rows[1].has_children);
        assert!(!rows[1].expanded);
        assert_eq!(rows[1].due, 45);
    }

    #[test]
    fn expanding_inserts_exactly_that_nodes_children() {
        let mut tree = fixture();
        assert!(tree.set_expanded("Word Skills", true));
        let rows = tree.visible_rows();
        assert_eq!(
            paths(&rows),
            vec![
                "Rubik",
                "Word Skills",
                "Word Skills::01 - THE BODY",
                "Word Skills::02 - SENSES",
                "Word Skills::03 - MIND",
            ]
        );
        assert!(rows[1].expanded);
        assert_eq!(rows[2].depth, 1);
        assert_eq!(rows[4].depth, 1);
        assert!(rows[2].has_children);

        assert!(tree.set_expanded("Word Skills::02 - SENSES", true));
        let rows = tree.visible_rows();
        assert_eq!(
            paths(&rows),
            vec![
                "Rubik",
                "Word Skills",
                "Word Skills::01 - THE BODY",
                "Word Skills::02 - SENSES",
                "Word Skills::02 - SENSES::2.2 - Taste",
                "Word Skills::03 - MIND",
            ]
        );
        assert_eq!(rows[4].depth, 2);
        assert_eq!(rows[4].leaf, "2.2 - Taste");
        assert_eq!(rows[4].due, 12);
        assert!(!rows[4].has_children);
    }

    #[test]
    fn set_expanded_reports_only_real_changes() {
        let mut tree = fixture();
        assert!(!tree.set_expanded("No Such Deck", true));
        assert!(!tree.set_expanded("Word Skills::nope", true));
        assert!(
            !tree.set_expanded("Word Skills", false),
            "already collapsed"
        );
        assert!(tree.set_expanded("Word Skills", true));
        assert!(!tree.set_expanded("Word Skills", true), "already expanded");
    }

    #[test]
    fn has_children_is_false_for_unknown_paths() {
        let tree = fixture();
        assert!(tree.has_children("Word Skills"));
        assert!(tree.has_children("Word Skills::02 - SENSES"));
        assert!(!tree.has_children("Word Skills::02 - SENSES::2.2 - Taste"));
        assert!(!tree.has_children("Rubik"));
        assert!(!tree.has_children("No Such Deck"));
    }

    #[test]
    fn parent_path_strips_one_segment() {
        assert_eq!(
            parent_path("Word Skills::02 - SENSES::2.2 - Taste"),
            Some("Word Skills::02 - SENSES")
        );
        assert_eq!(parent_path("Word Skills::02 - SENSES"), Some("Word Skills"));
        assert_eq!(parent_path("Word Skills"), None);
    }

    #[test]
    fn rows_carry_the_queue_split() {
        let stats = vec![
            DeckStat {
                deck_id: 1,
                name: "Spanish".into(),
                new_count: 4,
                learn_count: 3,
                review_count: 33,
            },
            DeckStat {
                deck_id: 2,
                name: "Spanish::Verbs".into(),
                new_count: 1,
                learn_count: 0,
                review_count: 9,
            },
        ];
        let mut tree = DeckTree::build(&stats);
        tree.set_expanded("Spanish", true);
        let rows = tree.visible_rows();

        let parent = &rows[0];
        assert_eq!((parent.new, parent.learn, parent.review), (4, 3, 33));
        assert_eq!(parent.due, 40, "due stays the aggregate total");

        let child = &rows[1];
        assert_eq!((child.new, child.learn, child.review), (1, 0, 9));
        assert_eq!(child.due, 10);
    }

    #[test]
    fn synthesized_ancestor_has_a_zero_split() {
        // "Word Skills" has no stat row of its own; it exists only as a parent.
        let stats = vec![DeckStat {
            deck_id: 1,
            name: "Word Skills::Taste".into(),
            new_count: 2,
            learn_count: 1,
            review_count: 5,
        }];
        let rows = DeckTree::build(&stats).visible_rows();
        let root = &rows[0];
        assert_eq!(root.leaf, "Word Skills");
        assert_eq!((root.new, root.learn, root.review, root.due), (0, 0, 0, 0));
    }
}
