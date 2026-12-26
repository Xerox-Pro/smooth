//! Deform one shared surface into a tapered ribbon. Only active during dismissal.
//! Each adjacent pair of rows defines a projective quad, so both edges meet even
//! if the icon is far to one side. No window pixels are read back to the CPU.
use smooth_shapes::Rect;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Matrix4x4, Vector2};

pub struct Genie {
    pub root: ContainerVisual,
    pieces: Vec<SpriteVisual>,
    path: Path,
    texture: Vector2,
    start: Instant,
    duration: Duration,
    next: Instant,
}

#[derive(Clone, Copy)]
struct Row {
    x: f32,
    y: f32,
    w: f32,
}
struct Path {
    r: Rect,
    to: (f32, f32),
}
fn smooth(v: f32) -> f32 {
    let t = v.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Path {
    fn row(&self, v: f32, t: f32) -> Row {
        let r = self.r;
        let (x, y) = self.to;
        let below = y >= r.cy();
        // u measures distance from the trailing edge toward the icon.
        let u = if below { v } else { 1.0 - v };
        let (far, near) = if below { (r.y, r.bottom().min(y)) } else { (r.bottom(), r.y.max(y)) };
        // The leading edge travels first. The last rows accelerate into the neck.
        let head = near + (y - near) * smooth(t / 0.62);
        let tail = far + (y - far) * smooth((t - 0.13) / 0.87);
        let pull = smooth((t - 0.36 * (1.0 - u)) / 0.62);
        let throat = (r.w * 0.12).clamp(6.0, 18.0) * (1.0 - 0.88 * smooth((t - 0.82) / 0.18));
        let width = r.w + (throat - r.w) * pull;
        let center = r.cx() + (x - r.cx()) * pull;
        Row { x: center - width * 0.5, y: tail + (head - tail) * u, w: width }
    }
}

// In homogeneous coordinates the lower edge has weight a.w/b.w.
// After perspective division its two corners coincide with the next strip.
fn quad(a: Row, b: Row, w: f32, h: f32) -> Matrix4x4 {
    let k = a.w / b.w;
    Matrix4x4 {
        M11: a.w / w,
        M12: 0.0,
        M13: 0.0,
        M14: 0.0,
        M21: (b.x * k - a.x) / h,
        M22: (b.y * k - a.y) / h,
        M23: 0.0,
        M24: (k - 1.0) / h,
        M31: 0.0,
        M32: 0.0,
        M33: 1.0,
        M34: 0.0,
        M41: a.x,
        M42: a.y,
        M43: 0.0,
        M44: 1.0,
    }
}

impl Genie {
    pub fn panel(source: &ContainerVisual, r: Rect, to: (f32, f32), duration: Duration) -> Result<Self> {
        let c = source.Compositor()?;
        let surface = c.CreateVisualSurface()?;
        let size = Vector2 { X: r.w, Y: r.h };
        surface.SetSourceVisual(source)?;
        surface.SetSourceOffset(Vector2 { X: r.x, Y: r.y })?;
        surface.SetSourceSize(size)?;
        Self::new(&c, &surface.cast()?, size, r, to, duration)
    }

    pub fn new(c: &Compositor, surface: &ICompositionSurface, texture: Vector2, r: Rect, to: (f32, f32), duration: Duration) -> Result<Self> {
        if duration.is_zero() || texture.X < 1.0 || texture.Y < 1.0 || r.h < 2.0 || r.w < 2.0 {
            return Err(Error::from_hresult(windows::Win32::Foundation::E_INVALIDARG));
        }
        let root = c.CreateContainerVisual()?;
        let count = ((r.h / 18.0).ceil() as usize).clamp(12, 36);
        let height = texture.Y / count as f32;
        let mut pieces = Vec::with_capacity(count);
        let children = root.Children()?;
        for i in 0..count {
            let brush = c.CreateSurfaceBrushWithSurface(surface)?;
            brush.SetStretch(CompositionStretch::None)?;
            brush.SetHorizontalAlignmentRatio(0.0)?;
            brush.SetVerticalAlignmentRatio(0.0)?;
            brush.SetOffset(Vector2 { X: 0.0, Y: -(i as f32) * height })?;
            let strip = c.CreateSpriteVisual()?;
            strip.SetBrush(&brush)?;
            strip.SetSize(Vector2 { X: texture.X, Y: height })?;
            strip.SetBorderMode(CompositionBorderMode::Hard)?;
            children.InsertAtTop(&strip)?;
            pieces.push(strip);
        }
        let start = Instant::now();
        let mut effect = Self { root, pieces, path: Path { r, to }, texture, start, duration, next: start };
        effect.tick(start)?;
        Ok(effect)
    }

    pub fn tick(&mut self, now: Instant) -> Result<Option<Instant>> {
        let end = self.start + self.duration;
        if now >= end {
            return Ok(None);
        }
        if now < self.next {
            return Ok(Some(self.next));
        }
        let t = (now - self.start).as_secs_f32() / self.duration.as_secs_f32();
        let n = self.pieces.len() as f32;
        let mut a = self.path.row(0.0, t);
        for (i, strip) in self.pieces.iter().enumerate() {
            let b = self.path.row((i + 1) as f32 / n, t);
            strip.SetTransformMatrix(quad(a, b, self.texture.X, self.texture.Y / n))?;
            a = b;
        }
        self.root.SetOpacity(1.0 - smooth((t - 0.82) / 0.18))?;
        self.next = (now + Duration::from_millis(14)).min(end);
        Ok(Some(self.next))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_shapes::rect;
    #[test]
    fn continuous_curves_toward_either_edge() {
        for y in [20.0, 1060.0] {
            let path = Path { r: rect(200.0, 180.0, 980.0, 720.0), to: (1630.0, y) };
            for step in 0..=100 {
                let t = step as f32 / 100.0;
                for i in 0..30 {
                    let a = path.row(i as f32 / 30.0, t);
                    let b = path.row((i + 1) as f32 / 30.0, t);
                    assert!(a.w > 0.0 && b.y >= a.y - 0.001);
                    let m = quad(a, b, 980.0, 24.0);
                    let divisor = m.M44 + 24.0 * m.M24;
                    for u in [0.0, 1.0] {
                        let x = (u * 980.0 * m.M11 + 24.0 * m.M21 + m.M41) / divisor;
                        assert!((x - (b.x + u * b.w)).abs() < 0.01);
                    }
                    assert!(((24.0 * m.M22 + m.M42) / divisor - b.y).abs() < 0.01);
                }
            }
            let middle = path.row(0.5, 1.0);
            assert!((middle.y - y).abs() < 0.001 && (middle.x + middle.w * 0.5 - 1630.0).abs() < 0.01);
        }
    }
}
