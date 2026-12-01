use starpsx_renderer::utils::Color;

pub fn nearest_scale(
    src: &[Color],
    src_w: usize,
    src_h: usize,
    dst: &mut [u8; 4],
    dst_w: usize,
    dst_h: usize,
) {
    debug_assert!(src_w > 0 && src_h > 0 && dst_w > 0 && dst_h > 0);
    debug_assert_eq!(src.len(), src_w * src_h);
    debug_assert_eq!(dst.len(), dst_w * dst_h * 4);

    let x_scale = (src_w << 16) / dst_w;

    for dst_y in 0..dst_h {
        let src_y = (dst_y * src_h) / dst_h;
        let src_row = src_y * src_w;
        let dst_row = dst_y * dst_w * 4;
        let mut fx = 0usize;

        for dst_x in 0..dst_w {
            let src_x = fx >> 16;
            fx += x_scale;
            let c = src[src_row + src_x];
            let di = dst_row + dst_x * 4;
            dst[di] = c.r;
            dst[di + 1] = c.g;
            dst[di + 2] = c.b;
            dst[di + 3] = if c.m == 0 { 0 } else { 0xFF };
        }
    }
}
