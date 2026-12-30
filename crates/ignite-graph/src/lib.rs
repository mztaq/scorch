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
        Self::empty()
    }
}

impl Graph {
    const fn empty() -> Self {
        Self {
            dependencies: [0; COUNT],
            ranks: [Rank::Background; COUNT],
        }
    }

    /// Propagate higher priority through transitive dependencies. Each node
    /// changes rank at most three times, including in a cyclic graph.
    pub const fn promote(&mut self, node: Node, rank: Rank) {
        let mut pending = 1_u8 << node as usize;
        while pending != 0 {
            let index = pending.trailing_zeros() as usize;
            pending &= pending - 1;
            if (self.ranks[index] as u8) < rank as u8 {
                self.ranks[index] = rank;
                pending |= self.dependencies[index];
            }
        }
    }

    pub const fn depends_on(&mut self, consumer: Node, dependency: Node) {
        self.dependencies[consumer as usize] |= 1 << dependency as usize;
        self.promote(dependency, self.rank(consumer));
    }

    pub const fn rank(&self, node: Node) -> Rank {
        self.ranks[node as usize]
    }

    #[cfg(any(not(ignite_blood), test))]
    const fn page(parser_script: bool) -> Self {
        use Node::*;
        let mut graph = Self::empty();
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

#[cfg(ignite_blood)]
pub fn priority(node: Node, parser_script: bool, preload: bool, prefetch: bool) -> Rank {
    match ignite_native::portable::policies::priority(node as u64, parser_script, preload, prefetch)
    {
        0 => Rank::Critical,
        1 => Rank::High,
        2 => Rank::Normal,
        3 => Rank::Background,
        _ => unreachable!("invalid Blood priority"),
    }
}

#[cfg(any(not(ignite_blood), test))]
/// Servo currently supplies parser metadata, preload IDs and initiators,
/// not a per-element dependency tree. Keep the two templates read-only.
pub fn template_priority(node: Node, parser_script: bool, preload: bool, prefetch: bool) -> Rank {
    static PAGES: [Graph; 2] = [Graph::page(false), Graph::page(true)];
    if prefetch {
        return Rank::Background;
    }
    if preload && matches!(node, Node::Font) {
        return Rank::Critical;
    }
    let rank = PAGES[usize::from(parser_script)].rank(node);
    if preload {
        rank.max(Rank::High)
    } else {
        rank
    }
}

#[cfg(not(ignite_blood))]
pub use template_priority as priority;

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(ignite_blood)]
    #[test]
    fn blood_matches_every_page_template() {
        use Node::*;
        for node in [Paint, Layout, Parser, Style, Font, Script, Image, Prefetch] {
            for bits in 0..8 {
                let (parser, preload, prefetch) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
                assert_eq!(
                    priority(node, parser, preload, prefetch),
                    template_priority(node, parser, preload, prefetch)
                );
            }
        }
    }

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
        assert_eq!(priority(Node::Font, false, true, false), Rank::Critical);
        assert_eq!(priority(Node::Font, false, false, false), Rank::High);
        assert_eq!(priority(Node::Font, false, true, true), Rank::Background);
        assert_eq!(priority(Node::Script, true, false, false), Rank::Critical);
        assert_eq!(priority(Node::Script, false, false, false), Rank::High);
        assert_eq!(priority(Node::Image, false, true, false), Rank::High);
        assert_eq!(priority(Node::Image, false, false, false), Rank::Normal);
        assert_eq!(priority(Node::Style, true, true, true), Rank::Background);
    }
}
