/// Integer rectangle in physical pixels, relative to the parent window's client area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectI32 {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RectI32 {
    /// Converts a logical rect (`x`, `y`, `w`, `h`) to physical pixels, rounding each edge so
    /// adjacent rects share an edge with no gap or overlap.
    pub fn from_logical(x: f32, y: f32, w: f32, h: f32, scale: f32) -> Self {
        Self {
            left: (x * scale).round() as i32,
            top: (y * scale).round() as i32,
            right: ((x + w) * scale).round() as i32,
            bottom: ((y + h) * scale).round() as i32,
        }
    }

    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unscaled_is_identity() {
        let r = RectI32::from_logical(0.0, 40.0, 1280.0, 760.0, 1.0);
        assert_eq!((r.left, r.top, r.right, r.bottom), (0, 40, 1280, 800));
    }

    #[test]
    fn fractional_scale_rounds_edges_not_sizes() {
        let r = RectI32::from_logical(0.0, 40.0, 1000.0, 500.0, 1.25);
        assert_eq!((r.left, r.top, r.right, r.bottom), (0, 50, 1250, 675));
        assert_eq!((r.width(), r.height()), (1250, 625));
    }
}
