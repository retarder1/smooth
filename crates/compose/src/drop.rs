//! Outlines for the compositor: glass that is neither a box nor a ball.
use crate::glass::span;
use smooth_shapes::drop::outline;
use std::time::Duration;
use windows::core::*;
use windows::Graphics::{IGeometrySource2D, IGeometrySource2D_Impl};
use windows::Win32::Foundation::E_NOTIMPL;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::System::WinRT::Graphics::Direct2D::*;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Source(ID2D1Geometry);
impl IGeometrySource2D_Impl for Source_Impl {}
impl IGeometrySource2DInterop_Impl for Source_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.0.clone())
    }
    fn TryGetGeometryUsingFactory(&self, _: Ref<ID2D1Factory>) -> Result<ID2D1Geometry> {
        Err(E_NOTIMPL.into())
    }
}

/// A drop on its way. `forms`: at which part of the time it has which shape, see `outline`; the first is where it starts.
/// `top` is the upper end of its box, measured from the origin of the geometry.
pub fn geometry(c: &Compositor, d: f32, top: f32, tip_up: bool, forms: &[(f32, f32)], time: Duration) -> Result<CompositionPathGeometry> {
    // The compositor may read an outline whenever it likes, also from a thread of its own.
    let factory: ID2D1Factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None)? };
    let path = |k: f32| -> Result<CompositionPath> {
        let v = |p: (f32, f32)| Vector2 { X: p.0, Y: p.1 + top };
        let (start, curves) = outline(d, k, tip_up);
        let g = unsafe {
            let g = factory.CreatePathGeometry()?;
            let s = g.Open()?;
            s.BeginFigure(v(start), D2D1_FIGURE_BEGIN_FILLED);
            for [a, b, c] in curves {
                s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(a), point2: v(b), point3: v(c) });
            }
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
            s.Close()?;
            g
        };
        let source: IGeometrySource2D = Source(g.cast()?).into();
        CompositionPath::Create(&source)
    };
    let first = path(forms.first().map_or(0.0, |f| f.1))?;
    let geo = c.CreatePathGeometryWithPath(&first)?;
    if forms.len() > 1 && !time.is_zero() {
        let a = c.CreatePathKeyFrameAnimation()?;
        a.InsertKeyFrame(0.0, &first)?;
        for (t, k) in &forms[1..] {
            a.InsertKeyFrame(*t, &path(*k)?)?;
        }
        a.SetDuration(span(time))?;
        geo.StartAnimation(h!("Path"), &a)?;
    }
    Ok(geo)
}
