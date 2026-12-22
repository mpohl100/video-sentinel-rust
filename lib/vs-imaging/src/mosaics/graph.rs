use super::WrappedMosaic;

/// A graph represented by a square, undirected adjacency matrix.
#[derive(Clone, Debug, Default)]
pub struct Graph {
    adjacency_matrix: Vec<Vec<bool>>,
}

impl Graph {
    /// Creates a graph with `vertex_count` isolated vertices.
    #[must_use]
    pub fn new(vertex_count: usize) -> Self {
        Self {
            adjacency_matrix: vec![vec![false; vertex_count]; vertex_count],
        }
    }

    /// Adds an undirected edge between vertices `u` and `v`.
    pub fn add_edge(&mut self, u: usize, v: usize) {
        self.adjacency_matrix[u][v] = true;
        self.adjacency_matrix[v][u] = true;
    }

    /// Finds connected components in ascending start-vertex and neighbor order.
    ///
    /// Vertices inside each component are in depth-first traversal order.
    #[must_use]
    pub fn find_subgraphs(&self) -> Vec<Vec<usize>> {
        let vertex_count = self.width();
        let mut visited = vec![false; vertex_count];
        let mut subgraphs = Vec::new();

        for start in 0..vertex_count {
            if !visited[start] {
                let mut subgraph = Vec::new();
                dfs(start, &self.adjacency_matrix, &mut visited, &mut subgraph);
                subgraphs.push(subgraph);
            }
        }

        subgraphs
    }

    /// Returns the connected vertices adjacent to `vertex` in ascending order.
    #[must_use]
    pub fn get_connections(&self, vertex: usize) -> Vec<usize> {
        self.adjacency_matrix[vertex]
            .iter()
            .enumerate()
            .filter_map(|(index, &connected)| connected.then_some(index))
            .collect()
    }

    /// Returns the number of vertices in the graph.
    #[must_use]
    pub fn width(&self) -> usize {
        self.adjacency_matrix.len()
    }
}

/// Visits `vertex` and its reachable neighbors using ascending neighbor order.
///
/// The adjacency matrix must be square, and `visited` must have one entry per vertex.
pub fn dfs(
    vertex: usize,
    adjacency_matrix: &[Vec<bool>],
    visited: &mut [bool],
    subgraph: &mut Vec<usize>,
) {
    visited[vertex] = true;
    subgraph.push(vertex);

    for (neighbor, &connected) in adjacency_matrix[vertex].iter().enumerate() {
        if connected && !visited[neighbor] {
            dfs(neighbor, adjacency_matrix, visited, subgraph);
        }
    }
}

/// Merges connected primary and secondary mosaics using caller-supplied callbacks.
///
/// The graph is bipartite: connection predicates are evaluated only for primary-secondary
/// pairs. Isolated inputs are retained as singleton results.
pub struct MosaicMerger<C, P>
where
    C: Fn(WrappedMosaic, WrappedMosaic) -> Result<WrappedMosaic, String>,
    P: Fn(&WrappedMosaic, &WrappedMosaic) -> Result<bool, String>,
{
    primary_mosaics: Vec<WrappedMosaic>,
    secondary_mosaics: Vec<WrappedMosaic>,
    connect: C,
    is_connected: P,
    graph: Graph,
}

impl<C, P> MosaicMerger<C, P>
where
    C: Fn(WrappedMosaic, WrappedMosaic) -> Result<WrappedMosaic, String>,
    P: Fn(&WrappedMosaic, &WrappedMosaic) -> Result<bool, String>,
{
    /// Creates a merger, indexing primary mosaics before secondary mosaics.
    pub fn new(
        primary_mosaics: Vec<WrappedMosaic>,
        secondary_mosaics: Vec<WrappedMosaic>,
        connect: C,
        is_connected: P,
    ) -> Self {
        Self {
            primary_mosaics,
            secondary_mosaics,
            connect,
            is_connected,
            graph: Graph::default(),
        }
    }

    /// Connects every component and returns one mosaic for each component.
    ///
    /// Components are started at their smallest input index. Connection and predicate errors
    /// are returned immediately. For each visited vertex, callbacks run for every adjacent edge
    /// before recursion, so each undirected edge is processed from both endpoints.
    ///
    /// # Errors
    ///
    /// Returns the first error produced by the connection predicate or merge callback.
    pub fn connect_all_mosaics(&mut self) -> Result<Vec<WrappedMosaic>, String> {
        self.build_graph()?;
        self.graph
            .find_subgraphs()
            .into_iter()
            .map(|component| self.connect_component(component))
            .collect()
    }

    fn build_graph(&mut self) -> Result<(), String> {
        let primary_count = self.primary_mosaics.len();
        self.graph = Graph::new(primary_count + self.secondary_mosaics.len());

        for (primary_index, primary) in self.primary_mosaics.iter().enumerate() {
            for (secondary_index, secondary) in self.secondary_mosaics.iter().enumerate() {
                if (self.is_connected)(primary, secondary)? {
                    self.graph
                        .add_edge(primary_index, primary_count + secondary_index);
                }
            }
        }

        Ok(())
    }

    fn connect_component(&self, mut component: Vec<usize>) -> Result<WrappedMosaic, String> {
        if component.len() == 1 {
            return Ok(self.get_mosaic_by_index(component[0]));
        }

        component.sort_unstable();
        let merged_mosaic = self.get_mosaic_by_index(component[0]);
        let mut visited = vec![false; self.graph.width()];
        self.merge_connections(merged_mosaic.clone(), component[0], &mut visited)?;
        Ok(merged_mosaic)
    }

    fn merge_connections(
        &self,
        mosaic_to_connect_to: WrappedMosaic,
        index: usize,
        visited: &mut [bool],
    ) -> Result<(), String> {
        if visited[index] {
            return Ok(());
        }
        visited[index] = true;

        let mut mosaic_to_connect_to = mosaic_to_connect_to;
        let connections = self.graph.get_connections(index);
        for &connection in &connections {
            let mosaic_to_connect = self.get_mosaic_by_index(connection);
            mosaic_to_connect_to = if self.is_primary_by_index(connection) {
                (self.connect)(mosaic_to_connect, mosaic_to_connect_to.clone())?
            } else {
                (self.connect)(mosaic_to_connect_to.clone(), mosaic_to_connect)?
            };
        }

        for connection in connections {
            self.merge_connections(mosaic_to_connect_to.clone(), connection, visited)?;
        }

        Ok(())
    }

    fn get_mosaic_by_index(&self, index: usize) -> WrappedMosaic {
        if index < self.primary_mosaics.len() {
            self.primary_mosaics[index].clone()
        } else {
            self.secondary_mosaics[index - self.primary_mosaics.len()].clone()
        }
    }

    fn is_primary_by_index(&self, index: usize) -> bool {
        index < self.primary_mosaics.len()
    }
}

#[cfg(test)]
mod tests {
    use super::{Graph, MosaicMerger, dfs};
    use crate::{mosaics::WrappedMosaic, slices::SliceMatrix, slices::WrappedRgbImage};
    use std::cell::RefCell;
    use uuid::Uuid;

    fn mosaic() -> WrappedMosaic {
        WrappedMosaic::new(SliceMatrix::new(WrappedRgbImage::new_with_color(
            1,
            1,
            [0, 0, 0],
        )))
    }

    #[test]
    fn graph_components_follow_ascending_dfs_order_and_keep_isolates() {
        let mut graph = Graph::new(6);
        graph.add_edge(0, 2);
        graph.add_edge(0, 1);
        graph.add_edge(3, 4);

        assert_eq!(
            graph.find_subgraphs(),
            vec![vec![0, 1, 2], vec![3, 4], vec![5]]
        );

        let mut visited = vec![false; 6];
        let mut subgraph = Vec::new();
        dfs(3, &vec![vec![false; 6]; 6], &mut visited, &mut subgraph);
        assert_eq!(subgraph, vec![3]);
    }

    #[test]
    fn merger_retains_isolated_primary_and_secondary_mosaics_in_input_order() {
        let primary = vec![mosaic(), mosaic()];
        let secondary = vec![mosaic()];
        let expected = primary
            .iter()
            .chain(&secondary)
            .map(WrappedMosaic::get_uuid)
            .collect::<Vec<Uuid>>();
        let mut merger = MosaicMerger::new(
            primary,
            secondary,
            |left, _right| Ok(left),
            |_primary, _secondary| Ok(false),
        );

        let connected = merger.connect_all_mosaics().unwrap();
        assert_eq!(
            connected
                .iter()
                .map(WrappedMosaic::get_uuid)
                .collect::<Vec<_>>(),
            expected
        );
    }

    #[test]
    fn merger_preserves_primary_secondary_callback_order_and_repeats_edges() {
        let primary = vec![mosaic(), mosaic()];
        let secondary = vec![mosaic()];
        let primary_ids = primary
            .iter()
            .map(WrappedMosaic::get_uuid)
            .collect::<Vec<_>>();
        let secondary_id = secondary[0].get_uuid();
        let predicate_primary_ids = primary_ids.clone();
        let predicate_secondary_id = secondary_id;
        let calls = RefCell::new(Vec::new());
        let mut merger = MosaicMerger::new(
            primary,
            secondary,
            |left, right| {
                calls.borrow_mut().push((left.get_uuid(), right.get_uuid()));
                Ok(right)
            },
            move |candidate_primary, candidate_secondary| {
                Ok(candidate_secondary.get_uuid() == predicate_secondary_id
                    && predicate_primary_ids.contains(&candidate_primary.get_uuid()))
            },
        );

        let results = merger.connect_all_mosaics().unwrap();

        assert_eq!(results[0].get_uuid(), primary_ids[0]);
        assert_eq!(
            *calls.borrow(),
            vec![
                (primary_ids[0], secondary_id),
                (primary_ids[0], secondary_id),
                (primary_ids[1], secondary_id),
                (secondary_id, secondary_id),
            ]
        );
    }

    #[test]
    fn merger_propagates_connection_predicate_errors() {
        let mut merger = MosaicMerger::new(
            vec![mosaic()],
            vec![mosaic()],
            |left, _right| Ok(left),
            |_primary, _secondary| Err("predicate failed".to_owned()),
        );

        assert!(matches!(
            merger.connect_all_mosaics(),
            Err(error) if error == "predicate failed"
        ));
    }

    #[test]
    fn merger_propagates_connect_callback_errors() {
        let mut merger = MosaicMerger::new(
            vec![mosaic()],
            vec![mosaic()],
            |_left, _right| Err("connect failed".to_owned()),
            |_primary, _secondary| Ok(true),
        );

        assert!(matches!(
            merger.connect_all_mosaics(),
            Err(error) if error == "connect failed"
        ));
    }
}
