// SPDX-License-Identifier: MPL-2.0
//! Fixed-size render dependency graph. Edges point from a consumer to its
//! prerequisites. No resource URLs, global history or speculative fetches.

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Rank {
    Background,
    Normal,
    High,
    Critical,
}

#[derive(Clone, Copy, Debug)]
pub enum Node {
    Paint,
    Layout,
    Parser,
    Style,
    Font,
    Script,
    Image,
    Prefetch,
}

const COUNT: usize = 8;

#[derive(Clone)]
pub struct Graph {
    dependencies: [u8; COUNT],
    ranks: [Rank; COUNT],
}

impl Default for Graph {
    fn default() -> Self {
        Self {
            dependencies: [0; COUNT],
            ranks: [Rank::Background; COUNT],
        }
    }
}

impl Graph {
    /// Propagate higher priority through transitive dependencies. Each node
    /// changes rank at most three times, including in a cyclic graph.
    pub fn promote(&mut self, node: Node, rank: Rank) {
        let mut pending = 1_u8 << node as usize;
        while pending != 0 {
            let index = pending.trailing_zeros() as usize;
            pending &= pending - 1;
            if self.ranks[index] < rank {
                self.ranks[index] = rank;
                pending |= self.dependencies[index];
            }
        }
    }

    pub fn depends_on(&mut self, consumer: Node, dependency: Node) {
        self.dependencies[consumer as usize] |= 1 << dependency as usize;
        self.promote(dependency, self.rank(consumer));
    }

    pub fn rank(&self, node: Node) -> Rank {
        self.ranks[node as usize]
    }

    fn page(parser_script: bool) -> Self {
        use Node::*;
        let mut graph = Self::default();
        graph.depends_on(Paint, Layout);
        graph.depends_on(Layout, Style);
        graph.depends_on(Layout, Parser);
        if parser_script {
            graph.depends_on(Parser, Script);
        }
        graph.promote(Paint, Rank::Critical);
        graph.promote(Font, Rank::High);
        graph.promote(Script, Rank::High);
        graph.promote(Image, Rank::Normal);
        graph
    }
}

/// Servo currently supplies parser metadata, preload IDs and initiators,
/// not a per-element dependency tree. Keep the two templates read-only.
pub fn priority(node: Node, parser_script: bool, preload: bool, prefetch: bool) -> Rank {
    static PAGES: std::sync::OnceLock<[Graph; 2]> = std::sync::OnceLock::new();
    let pages = PAGES.get_or_init(|| [Graph::page(false), Graph::page(true)]);
    if prefetch {
        return Rank::Background;
    }
    let rank = pages[usize::from(parser_script)].rank(node);
    if preload {
        rank.max(Rank::High)
    } else {
        rank
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn criticality_propagates_through_cycles_and_late_edges() {
        let mut graph = Graph::default();
        graph.promote(Node::Paint, Rank::Critical);
        graph.depends_on(Node::Paint, Node::Layout);
        graph.depends_on(Node::Layout, Node::Paint);
        graph.depends_on(Node::Layout, Node::Style);
        graph.promote(Node::Style, Rank::Normal);
        assert_eq!(graph.rank(Node::Style), Rank::Critical);
        assert_eq!(graph.rank(Node::Image), Rank::Background);
    }

    #[test]
    fn metadata_changes_only_the_requested_resource() {
        assert_eq!(priority(Node::Script, true, false, false), Rank::Critical);
        assert_eq!(priority(Node::Script, false, false, false), Rank::High);
        assert_eq!(priority(Node::Image, false, true, false), Rank::High);
        assert_eq!(priority(Node::Image, false, false, false), Rank::Normal);
        assert_eq!(priority(Node::Style, true, true, true), Rank::Background);
    }
}
