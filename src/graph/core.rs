use std::collections::HashMap;

use petgraph::graph::{DiGraph, EdgeIndex, NodeIndex};
use petgraph::visit::{
    Data, GraphBase, IntoEdgeReferences, IntoEdges, IntoNeighbors, IntoNodeIdentifiers, NodeCount,
    NodeIndexable, Visitable,
};
use serde::{Deserialize, Serialize};

// ── Types ─────────────────────────────────────────────────────────────────────

/// A node in the concept graph representing one wiki page.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageNode {
    /// Slug identifying this page within its wiki.
    pub slug: String,
    /// Display title of the page.
    pub title: String,
    /// Frontmatter type of the page.
    pub r#type: String,
    /// True for cross-wiki placeholder nodes not present in the local index.
    #[serde(default)]
    pub external: bool,
}

/// A directed edge in the wiki concept graph with a relation label.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LabeledEdge {
    /// Relation label (e.g. `"links-to"`, `"cites"`, `"supersedes"`).
    pub relation: String,
}

pub(super) type InnerGraph = DiGraph<PageNode, LabeledEdge>;

/// Directed graph type used for the wiki concept graph.
/// Wraps petgraph `DiGraph` and maintains `slug_to_node` for O(1) slug lookup.
#[derive(Clone)]
pub struct WikiGraph {
    pub(super) inner: InnerGraph,
    slug_to_node: HashMap<String, NodeIndex>,
}

impl WikiGraph {
    /// Create an empty graph with no nodes or edges.
    pub fn new() -> Self {
        Self {
            inner: InnerGraph::new(),
            slug_to_node: HashMap::new(),
        }
    }

    /// Return the `NodeIndex` for `slug`, or `None` if not present.
    pub fn node_for_slug(&self, slug: &str) -> Option<NodeIndex> {
        self.slug_to_node.get(slug).copied()
    }

    /// Add a page node and register it in the slug index; return its index.
    pub fn add_node(&mut self, node: PageNode) -> NodeIndex {
        let slug = node.slug.clone();
        let idx = self.inner.add_node(node);
        self.slug_to_node.insert(slug, idx);
        idx
    }

    /// Add a directed edge from `a` to `b` with label `w`; return its index.
    pub fn add_edge(&mut self, a: NodeIndex, b: NodeIndex, w: LabeledEdge) -> EdgeIndex {
        self.inner.add_edge(a, b, w)
    }

    /// Iterate over all node indices in the graph.
    pub fn node_indices(&self) -> impl Iterator<Item = NodeIndex> + '_ {
        self.inner.node_indices()
    }

    /// Iterate over all edge indices in the graph.
    pub fn edge_indices(&self) -> impl Iterator<Item = EdgeIndex> + '_ {
        self.inner.edge_indices()
    }

    /// Return the total number of nodes.
    pub fn node_count(&self) -> usize {
        self.inner.node_count()
    }

    /// Return the total number of edges.
    pub fn edge_count(&self) -> usize {
        self.inner.edge_count()
    }

    /// Iterate over neighbors of `n` in direction `d` (Incoming or Outgoing).
    pub fn neighbors_directed(
        &self,
        n: NodeIndex,
        d: petgraph::Direction,
    ) -> impl Iterator<Item = NodeIndex> + '_ {
        self.inner.neighbors_directed(n, d)
    }

    /// Iterate over edges incident to `n` in direction `d`.
    pub fn edges_directed(
        &self,
        n: NodeIndex,
        d: petgraph::Direction,
    ) -> petgraph::graph::Edges<'_, LabeledEdge, petgraph::Directed> {
        self.inner.edges_directed(n, d)
    }

    /// Return the source and target node indices for edge `e`, or `None` if removed.
    pub fn edge_endpoints(&self, e: EdgeIndex) -> Option<(NodeIndex, NodeIndex)> {
        self.inner.edge_endpoints(e)
    }

    /// Find the edge index between `a` and `b`, or `None` if no such edge exists.
    pub fn find_edge(&self, a: NodeIndex, b: NodeIndex) -> Option<EdgeIndex> {
        self.inner.find_edge(a, b)
    }

    /// Iterate over neighbors of `n` ignoring edge direction.
    pub fn neighbors_undirected(&self, n: NodeIndex) -> impl Iterator<Item = NodeIndex> + '_ {
        self.inner.neighbors_undirected(n)
    }

    /// Iterate over all outgoing edges from `n`.
    pub fn edges(
        &self,
        n: NodeIndex,
    ) -> petgraph::graph::Edges<'_, LabeledEdge, petgraph::Directed> {
        self.inner.edges(n)
    }
}

impl std::ops::Index<NodeIndex> for WikiGraph {
    type Output = PageNode;
    fn index(&self, idx: NodeIndex) -> &PageNode {
        &self.inner[idx]
    }
}

impl std::ops::Index<EdgeIndex> for WikiGraph {
    type Output = LabeledEdge;
    fn index(&self, idx: EdgeIndex) -> &LabeledEdge {
        &self.inner[idx]
    }
}

impl Default for WikiGraph {
    fn default() -> Self {
        Self::new()
    }
}

impl GraphBase for WikiGraph {
    type NodeId = NodeIndex;
    type EdgeId = EdgeIndex;
}

impl Data for WikiGraph {
    type NodeWeight = PageNode;
    type EdgeWeight = LabeledEdge;
}

impl NodeCount for WikiGraph {
    fn node_count(&self) -> usize {
        self.inner.node_count()
    }
}

impl NodeIndexable for WikiGraph {
    fn node_bound(&self) -> usize {
        self.inner.node_bound()
    }

    fn to_index(&self, ix: NodeIndex) -> usize {
        self.inner.to_index(ix)
    }

    fn from_index(&self, ix: usize) -> NodeIndex {
        self.inner.from_index(ix)
    }
}

impl Visitable for WikiGraph {
    type Map = <InnerGraph as Visitable>::Map;

    fn visit_map(&self) -> Self::Map {
        self.inner.visit_map()
    }

    fn reset_map(&self, map: &mut Self::Map) {
        self.inner.reset_map(map);
    }
}

impl<'a> IntoNodeIdentifiers for &'a WikiGraph {
    type NodeIdentifiers = <&'a InnerGraph as IntoNodeIdentifiers>::NodeIdentifiers;

    fn node_identifiers(self) -> Self::NodeIdentifiers {
        (&self.inner).node_identifiers()
    }
}

impl<'a> IntoNeighbors for &'a WikiGraph {
    type Neighbors = <&'a InnerGraph as IntoNeighbors>::Neighbors;

    fn neighbors(self, n: NodeIndex) -> Self::Neighbors {
        self.inner.neighbors(n)
    }
}

impl<'a> IntoEdges for &'a WikiGraph {
    type Edges = <&'a InnerGraph as IntoEdges>::Edges;

    fn edges(self, a: NodeIndex) -> Self::Edges {
        self.inner.edges(a)
    }
}

impl<'a> IntoEdgeReferences for &'a WikiGraph {
    type EdgeRef = <&'a InnerGraph as IntoEdgeReferences>::EdgeRef;
    type EdgeReferences = <&'a InnerGraph as IntoEdgeReferences>::EdgeReferences;

    fn edge_references(self) -> Self::EdgeReferences {
        self.inner.edge_references()
    }
}

impl Serialize for WikiGraph {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.inner.serialize(s)
    }
}

impl<'de> Deserialize<'de> for WikiGraph {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let inner = InnerGraph::deserialize(d)?;
        let slug_to_node = inner
            .node_indices()
            .map(|idx| (inner[idx].slug.clone(), idx))
            .collect();
        Ok(Self {
            inner,
            slug_to_node,
        })
    }
}

/// DiGraph never returns None for edges that exist in the graph.
/// All call sites hold an EdgeIndex obtained from the same graph iteration,
/// so the edge is guaranteed to be present.
pub(super) fn endpoints(g: &WikiGraph, e: EdgeIndex) -> (NodeIndex, NodeIndex) {
    g.edge_endpoints(e)
        .expect("edge index from graph iteration must be valid")
}
