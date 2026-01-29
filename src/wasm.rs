use std::collections::{HashMap, HashSet};

use anyhow::anyhow;
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use crate::{
    CanvasSize, Diagram, EdgeOverride, EdgeStylePatch, EdgeStyleOverride, LayoutOverrides,
    NodeStylePatch, NodeStyleOverride, Point, align_geometry, edge_identifier,
    merge_source_and_overrides, split_source_and_overrides, LAYOUT_BLOCK_START,
};

const DEFAULT_SOURCE_PATH: &str = "browser.mmd";

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct LayoutUpdate {
    #[serde(default)]
    nodes: HashMap<String, Option<Point>>,
    #[serde(default)]
    edges: HashMap<String, EdgeOverrideUpdate>,
}

#[derive(Debug, Deserialize, Default)]
struct EdgeOverrideUpdate {
    #[serde(default)]
    points: Option<Vec<Point>>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct StyleUpdate {
    #[serde(default)]
    node_styles: HashMap<String, Option<NodeStylePatch>>,
    #[serde(default)]
    edge_styles: HashMap<String, Option<EdgeStylePatch>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DiagramPayload {
    source_path: String,
    background: String,
    auto_size: CanvasSize,
    render_size: CanvasSize,
    nodes: Vec<NodePayload>,
    edges: Vec<EdgePayload>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    subgraphs: Vec<SubgraphPayload>,
    source: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct NodePayload {
    id: String,
    label: String,
    shape: String,
    auto_position: Point,
    rendered_position: Point,
    #[serde(skip_serializing_if = "Option::is_none")]
    override_position: Option<Point>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fill_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stroke_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text_color: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    membership: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SubgraphPayload {
    id: String,
    label: String,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    label_x: f32,
    label_y: f32,
    depth: usize,
    order: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct EdgePayload {
    id: String,
    from: String,
    to: String,
    label: Option<String>,
    kind: String,
    auto_points: Vec<Point>,
    rendered_points: Vec<Point>,
    #[serde(skip_serializing_if = "Option::is_none")]
    override_points: Option<Vec<Point>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    arrow_direction: Option<String>,
}

#[wasm_bindgen]
pub struct WasmEngine {
    definition: String,
    overrides: LayoutOverrides,
    source_path: String,
}

#[wasm_bindgen]
impl WasmEngine {
    #[wasm_bindgen(constructor)]
    pub fn new(source: &str) -> Result<WasmEngine, JsValue> {
        let (definition, mut overrides) = split_source_and_overrides(source)
            .map_err(to_js_error)?;
        let diagram = Diagram::parse(&definition).map_err(to_js_error)?;
        prune_overrides(&diagram, &mut overrides);

        Ok(WasmEngine {
            definition,
            overrides,
            source_path: DEFAULT_SOURCE_PATH.to_string(),
        })
    }

    #[wasm_bindgen(js_name = "setSource")]
    pub fn set_source(&mut self, source: &str) -> Result<(), JsValue> {
        let has_block = source
            .lines()
            .any(|line| line.trim().eq_ignore_ascii_case(LAYOUT_BLOCK_START));
        let (definition, parsed_overrides) = split_source_and_overrides(source)
            .map_err(to_js_error)?;
        let diagram = Diagram::parse(&definition).map_err(to_js_error)?;

        if has_block {
            self.overrides = parsed_overrides;
        }

        prune_overrides(&diagram, &mut self.overrides);
        self.definition = definition;
        Ok(())
    }

    #[wasm_bindgen(js_name = "setSourcePath")]
    pub fn set_source_path(&mut self, source_path: &str) {
        self.source_path = source_path.to_string();
    }

    #[wasm_bindgen(js_name = "getSource")]
    pub fn get_source(&self) -> Result<String, JsValue> {
        merge_source_and_overrides(&self.definition, &self.overrides).map_err(to_js_error)
    }

    #[wasm_bindgen(js_name = "computePayload")]
    pub fn compute_payload(&self, background: &str) -> Result<JsValue, JsValue> {
        let diagram = Diagram::parse(&self.definition).map_err(to_js_error)?;
        let layout = diagram.layout(Some(&self.overrides)).map_err(to_js_error)?;
        let geometry = align_geometry(
            &layout.final_positions,
            &layout.final_routes,
            &diagram.edges,
            &diagram.subgraphs,
        )
        .map_err(to_js_error)?;

        let mut nodes = Vec::new();
        for id in &diagram.order {
            let node = diagram
                .nodes
                .get(id)
                .ok_or_else(|| to_js_error(anyhow!("node '{id}' missing from diagram")))?;
            let auto_position = layout
                .auto_positions
                .get(id)
                .copied()
                .ok_or_else(|| to_js_error(anyhow!("auto layout missing node '{id}'")))?;
            let final_position = layout
                .final_positions
                .get(id)
                .copied()
                .ok_or_else(|| to_js_error(anyhow!("final layout missing node '{id}'")))?;
            let override_position = self.overrides.nodes.get(id).copied();
            let style = self.overrides.node_styles.get(id);
            let fill_color = style.and_then(|s| s.fill.clone());
            let stroke_color = style.and_then(|s| s.stroke.clone());
            let text_color = style.and_then(|s| s.text.clone());
            nodes.push(NodePayload {
                id: id.clone(),
                label: node.label.clone(),
                shape: node.shape.as_str().to_string(),
                auto_position,
                rendered_position: final_position,
                override_position,
                fill_color,
                stroke_color,
                text_color,
                membership: diagram.node_membership.get(id).cloned().unwrap_or_default(),
            });
        }

        let mut edges = Vec::new();
        for edge in &diagram.edges {
            let identifier = edge_identifier(edge);
            let auto_points = layout
                .auto_routes
                .get(&identifier)
                .cloned()
                .unwrap_or_default();
            let final_points = layout
                .final_routes
                .get(&identifier)
                .cloned()
                .unwrap_or_default();
            let manual_points = self
                .overrides
                .edges
                .get(&identifier)
                .map(|edge_override| edge_override.points.clone());
            let style = self.overrides.edge_styles.get(&identifier);
            let line_kind = style
                .and_then(|s| s.line)
                .unwrap_or(edge.kind)
                .as_str()
                .to_string();
            let color = style.and_then(|s| s.color.clone());
            let arrow_direction = style
                .and_then(|s| s.arrow)
                .map(|direction| direction.as_str().to_string());

            edges.push(EdgePayload {
                id: identifier,
                from: edge.from.clone(),
                to: edge.to.clone(),
                label: edge.label.clone(),
                kind: line_kind,
                auto_points,
                rendered_points: final_points,
                override_points: manual_points,
                color,
                arrow_direction,
            });
        }

        let mut subgraphs = Vec::new();
        for sg in &geometry.subgraphs {
            subgraphs.push(SubgraphPayload {
                id: sg.id.clone(),
                label: sg.label.clone(),
                x: sg.x,
                y: sg.y,
                width: sg.width,
                height: sg.height,
                label_x: sg.label_x,
                label_y: sg.label_y,
                depth: sg.depth,
                order: sg.order,
                parent_id: sg.parent_id.clone(),
            });
        }

        let source = merge_source_and_overrides(&self.definition, &self.overrides)
            .map_err(to_js_error)?;

        let payload = DiagramPayload {
            source_path: self.source_path.clone(),
            background: background.to_string(),
            auto_size: layout.auto_size,
            render_size: CanvasSize {
                width: geometry.width,
                height: geometry.height,
            },
            nodes,
            edges,
            subgraphs,
            source,
        };

        serde_wasm_bindgen::to_value(&payload).map_err(to_js_error)
    }

    #[wasm_bindgen(js_name = "updateLayout")]
    pub fn update_layout(&mut self, update: JsValue) -> Result<(), JsValue> {
        let update: LayoutUpdate = serde_wasm_bindgen::from_value(update).map_err(to_js_error)?;

        for (id, value) in update.nodes {
            match value {
                Some(point) => {
                    self.overrides.nodes.insert(id, point);
                }
                None => {
                    self.overrides.nodes.remove(&id);
                }
            }
        }

        for (id, value) in update.edges {
            match value.points {
                Some(points) if !points.is_empty() => {
                    self.overrides
                        .edges
                        .insert(id, EdgeOverride { points });
                }
                _ => {
                    self.overrides.edges.remove(&id);
                }
            }
        }

        Ok(())
    }

    #[wasm_bindgen(js_name = "updateStyle")]
    pub fn update_style(&mut self, update: JsValue) -> Result<(), JsValue> {
        let update: StyleUpdate = serde_wasm_bindgen::from_value(update).map_err(to_js_error)?;

        for (id, value) in update.node_styles {
            match value {
                Some(patch) => {
                    let mut current = self
                        .overrides
                        .node_styles
                        .remove(&id)
                        .unwrap_or_default();
                    apply_node_style_patch(&mut current, patch);
                    if current.is_empty() {
                        self.overrides.node_styles.remove(&id);
                    } else {
                        self.overrides.node_styles.insert(id, current);
                    }
                }
                None => {
                    self.overrides.node_styles.remove(&id);
                }
            }
        }

        for (id, value) in update.edge_styles {
            match value {
                Some(patch) => {
                    let mut current = self
                        .overrides
                        .edge_styles
                        .remove(&id)
                        .unwrap_or_default();
                    apply_edge_style_patch(&mut current, patch);
                    if current.is_empty() {
                        self.overrides.edge_styles.remove(&id);
                    } else {
                        self.overrides.edge_styles.insert(id, current);
                    }
                }
                None => {
                    self.overrides.edge_styles.remove(&id);
                }
            }
        }

        Ok(())
    }

    #[wasm_bindgen(js_name = "deleteNode")]
    pub fn delete_node(&mut self, node_id: &str) -> Result<bool, JsValue> {
        let mut diagram = Diagram::parse(&self.definition).map_err(to_js_error)?;
        if diagram.nodes.len() == 1 && diagram.nodes.contains_key(node_id) {
            return Err(to_js_error(anyhow!(
                "diagram must contain at least one node"
            )));
        }

        if !diagram.remove_node(node_id) {
            return Ok(false);
        }

        self.definition = diagram.to_definition();
        prune_overrides(&diagram, &mut self.overrides);
        Ok(true)
    }

    #[wasm_bindgen(js_name = "deleteEdge")]
    pub fn delete_edge(&mut self, edge_id: &str) -> Result<bool, JsValue> {
        let mut diagram = Diagram::parse(&self.definition).map_err(to_js_error)?;
        if !diagram.remove_edge_by_identifier(edge_id) {
            return Ok(false);
        }

        self.definition = diagram.to_definition();
        prune_overrides(&diagram, &mut self.overrides);
        Ok(true)
    }
}

fn to_js_error(err: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&err.to_string())
}

fn prune_overrides(diagram: &Diagram, overrides: &mut LayoutOverrides) {
    let node_ids: HashSet<String> = diagram.nodes.keys().cloned().collect();
    let edge_ids: HashSet<String> = diagram
        .edges
        .iter()
        .map(|edge| edge_identifier(edge))
        .collect();
    overrides.prune(&node_ids, &edge_ids);
}

fn apply_node_style_patch(target: &mut NodeStyleOverride, patch: NodeStylePatch) {
    if let Some(fill) = patch.fill {
        target.fill = fill;
    }
    if let Some(stroke) = patch.stroke {
        target.stroke = stroke;
    }
    if let Some(text) = patch.text {
        target.text = text;
    }
}

fn apply_edge_style_patch(target: &mut EdgeStyleOverride, patch: EdgeStylePatch) {
    if let Some(line) = patch.line {
        target.line = line;
    }
    if let Some(color) = patch.color {
        target.color = color;
    }
    if let Some(arrow) = patch.arrow {
        target.arrow = arrow;
    }
}
