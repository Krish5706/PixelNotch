//! Pure layout, reordering, and resizing for the floating Control Center's
//! borderless pill grid (`1x1` and `2x1` tiles, plus the `1x2` media card).

use serde::Deserialize;

use crate::layout::RectF;

/// One persisted Control Center tile entry in `TaskbarCfg::control_center_tiles`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ControlTileCfg {
    pub id: String,
    /// Column span: `1` for a standard pill, `2` for a full-width tile.
    pub span: u8,
}

impl Default for ControlTileCfg {
    fn default() -> Self {
        Self { id: String::new(), span: 1 }
    }
}

impl ControlTileCfg {
    pub fn new(id: impl Into<String>, span: u8) -> Self {
        Self { id: id.into(), span: span.clamp(1, 2) }
    }
}

/// Default floating Control Center tile order.
pub fn default_cc_tiles() -> Vec<ControlTileCfg> {
    [
        ("wifi", 1),
        ("media", 1),
        ("bt", 1),
        ("share", 1),
        ("focus", 1),
        ("night_light", 1),
        ("mirror", 1),
        ("record", 1),
        ("dark_mode", 1),
        ("quick_note", 1),
        ("settings", 1),
        ("battery", 1),
        ("timer", 1),
    ]
    .into_iter()
    .map(|(id, span)| ControlTileCfg::new(id, span))
    .collect()
}

/// Moves the tile at `from` to `to`, returning `true` if the order changed.
pub fn reorder_tile(tiles: &mut Vec<ControlTileCfg>, from: usize, to: usize) -> bool {
    if from >= tiles.len() || to >= tiles.len() || from == to {
        return false;
    }
    let item = tiles.remove(from);
    tiles.insert(to, item);
    true
}

/// Toggles a tile's width between `1` and `2` columns.
pub fn toggle_tile_span(tiles: &mut [ControlTileCfg], idx: usize) -> bool {
    let Some(t) = tiles.get_mut(idx) else { return false };
    t.span = if t.span >= 2 { 1 } else { 2 };
    true
}

/// Adds `id` if not already present.
pub fn add_tile(tiles: &mut Vec<ControlTileCfg>, id: &str) -> bool {
    if tiles.iter().any(|t| t.id == id) {
        return false;
    }
    tiles.push(ControlTileCfg::new(id, 1));
    true
}

/// Removes `id` if present.
pub fn remove_tile(tiles: &mut Vec<ControlTileCfg>, id: &str) -> bool {
    let before = tiles.len();
    tiles.retain(|t| t.id != id);
    tiles.len() != before
}

/// Lays out `tiles` in a 2-column borderless grid (`media` spans 2 rows tall).
pub fn layout_grid(tiles: &[ControlTileCfg], col_w: f32, gap: f32, row_h: f32) -> Vec<(String, RectF)> {
    let mut out = Vec::with_capacity(tiles.len());
    // Track the next free Y coordinate per column so a 2-row media card leaves
    // the adjacent column flowing naturally.
    let mut col_y = [0.0f32, 0.0f32];
    for t in tiles {
        let span = t.span.clamp(1, 2);
        let h = if t.id == "media" { row_h * 2.0 + gap } else { row_h };
        if span == 2 {
            let y = col_y[0].max(col_y[1]);
            out.push((t.id.clone(), RectF { x: 0.0, y, w: col_w * 2.0 + gap, h }));
            col_y[0] = y + h + gap;
            col_y[1] = y + h + gap;
        } else {
            let col = if col_y[0] <= col_y[1] { 0 } else { 1 };
            let x = if col == 0 { 0.0 } else { col_w + gap };
            let y = col_y[col];
            out.push((t.id.clone(), RectF { x, y, w: col_w, h }));
            col_y[col] = y + h + gap;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reorder_resize_add_remove_and_bounds_safety() {
        let mut tiles = default_cc_tiles();
        let n = tiles.len();
        assert!(reorder_tile(&mut tiles, 0, 2));
        assert_eq!(tiles[2].id, "wifi");
        assert!(!reorder_tile(&mut tiles, 99, 0));
        assert!(!reorder_tile(&mut tiles, 1, 1));

        assert!(toggle_tile_span(&mut tiles, 0));
        assert_eq!(tiles[0].span, 2);
        assert!(toggle_tile_span(&mut tiles, 0));
        assert_eq!(tiles[0].span, 1);
        assert!(!toggle_tile_span(&mut tiles, 99));

        assert!(!add_tile(&mut tiles, "wifi"));
        assert!(add_tile(&mut tiles, "magnifier"));
        assert_eq!(tiles.len(), n + 1);
        assert!(remove_tile(&mut tiles, "magnifier"));
        assert!(!remove_tile(&mut tiles, "magnifier"));
    }

    #[test]
    fn layout_grid_places_media_tall_and_wide_tiles_cleanly() {
        let tiles = vec![
            ControlTileCfg::new("wifi", 1),
            ControlTileCfg::new("media", 1),
            ControlTileCfg::new("bt", 1),
            ControlTileCfg::new("dark_mode", 2),
        ];
        let rects = layout_grid(&tiles, 140.0, 10.0, 44.0);
        // wifi at col 0 row 0; media at col 1 spanning 2 rows (98px); bt wraps to col 0 row 1
        assert_eq!(rects[0].1, RectF { x: 0.0, y: 0.0, w: 140.0, h: 44.0 });
        assert_eq!(rects[1].1, RectF { x: 150.0, y: 0.0, w: 140.0, h: 98.0 });
        assert_eq!(rects[2].1, RectF { x: 0.0, y: 54.0, w: 140.0, h: 44.0 });
        // full-width dark_mode starts below the tallest column (media bottom = 98 + 10 = 108)
        assert_eq!(rects[3].1, RectF { x: 0.0, y: 108.0, w: 290.0, h: 44.0 });
    }
}
