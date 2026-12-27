//! Frosted-glass backdrop for modal dialogs.
//!
//! Instead of dimming the whole screen with a flat dark scrim, the already
//! painted chart/panels are captured from the framebuffer and blurred with a
//! separable gaussian shader, then composited back with a light translucent
//! tint. Dialog windows sit in `Order::Foreground` above this layer so they
//! stay crisp and never get darkened.

use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use egui::{Color32, Context, Id, Order, PaintCallback, Rect, Sense};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Backdrop {
    state: Arc<Mutex<BlurState>>,
}

impl Backdrop {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(BlurState::default())),
        }
    }

    /// Blur what has been painted so far behind `rect` and tint it with `tint`
    /// (non-premultiplied RGBA, alpha = how much tint to mix over the blur).
    /// Falls back to a soft flat scrim when GL blur is unavailable.
    pub fn paint(&self, ctx: &Context, rect: Rect, tint: [f32; 4], fallback: Color32) {
        let failed = self.state.lock().map(|s| s.failed).unwrap_or(true);
        if failed {
            egui::Area::new(Id::new("rchart-backdrop-fallback"))
                .order(Order::Middle)
                .fixed_pos(rect.min)
                .interactable(false)
                .show(ctx, |ui| {
                    let (r, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
                    ui.painter()
                        .rect_filled(r, egui::CornerRadius::same(0), fallback);
                });
            return;
        }
        let state = self.state.clone();
        egui::Area::new(Id::new("rchart-backdrop"))
            .order(Order::Middle)
            .fixed_pos(rect.min)
            .interactable(false)
            .show(ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
                let cb = egui_glow::CallbackFn::new(move |info, painter| {
                    let Ok(mut guard) = state.lock() else { return };
                    if let Err(e) = guard.paint(painter.gl(), info, tint) {
                        eprintln!("rustchart: backdrop blur disabled ({e})");
                        guard.failed = true;
                    }
                });
                ui.painter().add(PaintCallback {
                    rect: r,
                    callback: Arc::new(cb),
                });
            });
    }
}

#[derive(Default)]
struct BlurState {
    gl: Option<GlBlur>,
    failed: bool,
}

impl BlurState {
    fn paint(
        &mut self,
        gl: &Arc<glow::Context>,
        info: egui::PaintCallbackInfo,
        tint: [f32; 4],
    ) -> Result<(), String> {
        let w = info.screen_size_px[0] as i32;
        let h = info.screen_size_px[1] as i32;
        if w <= 0 || h <= 0 {
            return Ok(());
        }
        let needs_new = match &self.gl {
            Some(b) => b.w != w || b.h != h,
            None => true,
        };
        if needs_new {
            if let Some(old) = self.gl.take() {
                unsafe { old.destroy(gl) };
            }
            self.gl = Some(unsafe { GlBlur::new(gl, w, h)? });
        }
        unsafe { self.gl.as_ref().unwrap().render(gl, tint)? };
        Ok(())
    }
}

struct GlBlur {
    w: i32,
    h: i32,
    hw: i32,
    hh: i32,
    tex_src: glow::Texture,
    tex_a: glow::Texture,
    tex_b: glow::Texture,
    fbo_a: glow::Framebuffer,
    fbo_b: glow::Framebuffer,
    program_blur: glow::Program,
    program_copy: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    // blur uniforms
    u_blur_tex: Option<glow::UniformLocation>,
    u_blur_step: Option<glow::UniformLocation>,
    // composite uniforms
    u_copy_tex: Option<glow::UniformLocation>,
    u_tint: Option<glow::UniformLocation>,
}

const VERT_SRC: &str = "#version 140
in vec2 a_pos;
out vec2 v_uv;
void main() {
    v_uv = a_pos * 0.5 + 0.5;
    gl_Position = vec4(a_pos, 0.0, 1.0);
}
";

const BLUR_FRAG_SRC: &str = "#version 140
in vec2 v_uv;
out vec4 frag_color;
uniform sampler2D u_tex;
uniform vec2 u_step;
void main() {
    vec3 c = texture(u_tex, v_uv).rgb * 0.2270270270;
    c += texture(u_tex, v_uv + u_step * 1.3846153846).rgb * 0.3162162162;
    c += texture(u_tex, v_uv - u_step * 1.3846153846).rgb * 0.3162162162;
    c += texture(u_tex, v_uv + u_step * 3.2307692308).rgb * 0.0702702703;
    c += texture(u_tex, v_uv - u_step * 3.2307692308).rgb * 0.0702702703;
    frag_color = vec4(c, 1.0);
}
";

const COPY_FRAG_SRC: &str = "#version 140
in vec2 v_uv;
out vec4 frag_color;
uniform sampler2D u_tex;
uniform vec4 u_tint;
void main() {
    vec3 c = texture(u_tex, v_uv).rgb;
    frag_color = vec4(mix(c, u_tint.rgb, u_tint.a), 1.0);
}
";

unsafe fn compile(gl: &glow::Context, ty: u32, src: &str) -> Result<glow::Shader, String> {
    let sh = gl.create_shader(ty)?;
    gl.shader_source(sh, src);
    gl.compile_shader(sh);
    if !gl.get_shader_compile_status(sh) {
        let log = gl.get_shader_info_log(sh);
        gl.delete_shader(sh);
        return Err(format!("shader compile failed: {log}"));
    }
    Ok(sh)
}

unsafe fn link(gl: &glow::Context, vs_src: &str, fs_src: &str) -> Result<glow::Program, String> {
    let vs = compile(gl, glow::VERTEX_SHADER, vs_src)?;
    let fs = match compile(gl, glow::FRAGMENT_SHADER, fs_src) {
        Ok(s) => s,
        Err(e) => {
            gl.delete_shader(vs);
            return Err(e);
        }
    };
    let program = gl.create_program()?;
    gl.attach_shader(program, vs);
    gl.attach_shader(program, fs);
    gl.bind_attrib_location(program, 0, "a_pos");
    gl.link_program(program);
    let ok = gl.get_program_link_status(program);
    let log = if ok {
        String::new()
    } else {
        gl.get_program_info_log(program)
    };
    gl.detach_shader(program, vs);
    gl.detach_shader(program, fs);
    gl.delete_shader(vs);
    gl.delete_shader(fs);
    if !ok {
        gl.delete_program(program);
        return Err(format!("program link failed: {log}"));
    }
    Ok(program)
}

unsafe fn make_target(
    gl: &glow::Context,
    w: i32,
    h: i32,
) -> Result<(glow::Texture, glow::Framebuffer), String> {
    let tex = gl.create_texture()?;
    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
    gl.tex_image_2d(
        glow::TEXTURE_2D,
        0,
        glow::RGBA8 as i32,
        w,
        h,
        0,
        glow::RGBA,
        glow::UNSIGNED_BYTE,
        glow::PixelUnpackData::Slice(None),
    );
    gl.tex_parameter_i32(
        glow::TEXTURE_2D,
        glow::TEXTURE_MIN_FILTER,
        glow::LINEAR as i32,
    );
    gl.tex_parameter_i32(
        glow::TEXTURE_2D,
        glow::TEXTURE_MAG_FILTER,
        glow::LINEAR as i32,
    );
    gl.tex_parameter_i32(
        glow::TEXTURE_2D,
        glow::TEXTURE_WRAP_S,
        glow::CLAMP_TO_EDGE as i32,
    );
    gl.tex_parameter_i32(
        glow::TEXTURE_2D,
        glow::TEXTURE_WRAP_T,
        glow::CLAMP_TO_EDGE as i32,
    );
    let fbo = gl.create_framebuffer()?;
    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
    gl.framebuffer_texture_2d(
        glow::FRAMEBUFFER,
        glow::COLOR_ATTACHMENT0,
        glow::TEXTURE_2D,
        Some(tex),
        0,
    );
    let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
    if status != glow::FRAMEBUFFER_COMPLETE {
        return Err(format!("framebuffer incomplete (0x{status:x})"));
    }
    Ok((tex, fbo))
}

impl GlBlur {
    unsafe fn new(gl: &glow::Context, w: i32, h: i32) -> Result<Self, String> {
        let hw = (w / 2).max(1);
        let hh = (h / 2).max(1);
        let program_blur = link(gl, VERT_SRC, BLUR_FRAG_SRC)?;
        let program_copy = match link(gl, VERT_SRC, COPY_FRAG_SRC) {
            Ok(p) => p,
            Err(e) => {
                gl.delete_program(program_blur);
                return Err(e);
            }
        };
        let tex_src = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex_src));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            w,
            h,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(None),
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MIN_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MAG_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_WRAP_S,
            glow::CLAMP_TO_EDGE as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_WRAP_T,
            glow::CLAMP_TO_EDGE as i32,
        );

        let (tex_a, fbo_a) = make_target(gl, hw, hh)?;
        let (tex_b, fbo_b) = make_target(gl, hw, hh)?;

        let vao = gl.create_vertex_array()?;
        let vbo = gl.create_buffer()?;
        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        let quad: [f32; 8] = [-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0];
        let bytes =
            std::slice::from_raw_parts(quad.as_ptr() as *const u8, std::mem::size_of_val(&quad));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STATIC_DRAW);
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);
        gl.bind_vertex_array(None);
        gl.bind_buffer(glow::ARRAY_BUFFER, None);

        let u_blur_tex = gl.get_uniform_location(program_blur, "u_tex");
        let u_blur_step = gl.get_uniform_location(program_blur, "u_step");
        let u_copy_tex = gl.get_uniform_location(program_copy, "u_tex");
        let u_tint = gl.get_uniform_location(program_copy, "u_tint");

        gl.bind_texture(glow::TEXTURE_2D, None);
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);

        Ok(Self {
            w,
            h,
            hw,
            hh,
            tex_src,
            tex_a,
            tex_b,
            fbo_a,
            fbo_b,
            program_blur,
            program_copy,
            vao,
            vbo,
            u_blur_tex,
            u_blur_step,
            u_copy_tex,
            u_tint,
        })
    }

    unsafe fn destroy(&self, gl: &glow::Context) {
        gl.delete_framebuffer(self.fbo_a);
        gl.delete_framebuffer(self.fbo_b);
        gl.delete_texture(self.tex_src);
        gl.delete_texture(self.tex_a);
        gl.delete_texture(self.tex_b);
        gl.delete_program(self.program_blur);
        gl.delete_program(self.program_copy);
        gl.delete_vertex_array(self.vao);
        gl.delete_buffer(self.vbo);
    }

    unsafe fn draw_quad(&self, gl: &glow::Context) {
        gl.bind_vertex_array(Some(self.vao));
        gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
    }

    unsafe fn blur_pass(
        &self,
        gl: &glow::Context,
        src: glow::Texture,
        dst_fbo: glow::Framebuffer,
        dst_tex: glow::Texture,
        step: (f32, f32),
    ) {
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(dst_fbo));
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(dst_tex),
            0,
        );
        gl.viewport(0, 0, self.hw, self.hh);
        gl.use_program(Some(self.program_blur));
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(src));
        gl.uniform_1_i32(self.u_blur_tex.as_ref(), 0);
        gl.uniform_2_f32(self.u_blur_step.as_ref(), step.0, step.1);
        self.draw_quad(gl);
    }

    unsafe fn render(&self, gl: &glow::Context, tint: [f32; 4]) -> Result<(), String> {
        // Capture what has been painted so far from the default framebuffer.
        gl.disable(glow::SCISSOR_TEST);
        gl.disable(glow::BLEND);
        gl.disable(glow::DEPTH_TEST);
        gl.disable(glow::CULL_FACE);
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(self.tex_src));
        gl.copy_tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, 0, 0, self.w, self.h);

        // Two separable gaussian iterations at half resolution.
        let dx = 1.0 / self.hw as f32;
        let dy = 1.0 / self.hh as f32;
        for (i, scale) in [1.6f32, 1.1].into_iter().enumerate() {
            let (src, first_dst_fbo, first_dst_tex) = if i == 0 {
                (self.tex_src, self.fbo_a, self.tex_a)
            } else {
                (self.tex_b, self.fbo_a, self.tex_a)
            };
            self.blur_pass(gl, src, first_dst_fbo, first_dst_tex, (dx * scale, 0.0));
            self.blur_pass(gl, self.tex_a, self.fbo_b, self.tex_b, (0.0, dy * scale));
        }

        // Composite the blurred image back over the full framebuffer.
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        gl.viewport(0, 0, self.w, self.h);
        gl.use_program(Some(self.program_copy));
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(self.tex_b));
        gl.uniform_1_i32(self.u_copy_tex.as_ref(), 0);
        gl.uniform_4_f32(self.u_tint.as_ref(), tint[0], tint[1], tint[2], tint[3]);
        self.draw_quad(gl);

        gl.bind_texture(glow::TEXTURE_2D, None);
        gl.bind_vertex_array(None);
        gl.use_program(None);
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        Ok(())
    }
}
