use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

pub const DISPLAY_SIZE: u32 = 40;
const SCALE: u32 = DISPLAY_SIZE / 8;

const HEAD_X: u32 = 8;
const HEAD_Y: u32 = 8;
const HAT_X: u32 = 40;
const HAT_Y: u32 = 8;

pub fn head_pixels(png: &[u8]) -> Result<Vec<u8>, String> {
    let skin = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map_err(|e| format!("Cannot read the skin image: {e}"))?
        .to_rgba8();
    let (width, height) = skin.dimensions();
    if width < 16 || height < 16 {
        return Err("The skin image has a wrong size.".into());
    }
    let has_hat = width >= HAT_X + 8 && height >= HAT_Y + 8;

    let mut pixels = vec![0u8; (DISPLAY_SIZE * DISPLAY_SIZE * 4) as usize];
    for y in 0..DISPLAY_SIZE {
        for x in 0..DISPLAY_SIZE {
            let base = skin.get_pixel(HEAD_X + x / SCALE, HEAD_Y + y / SCALE).0;
            let mut pixel = [base[0], base[1], base[2], base[3]];
            if has_hat {
                let hat = skin.get_pixel(HAT_X + x / SCALE, HAT_Y + y / SCALE).0;
                if hat[3] > 0 {
                    let alpha = hat[3] as u32;
                    for channel in 0..3 {
                        pixel[channel] = ((hat[channel] as u32 * alpha
                            + pixel[channel] as u32 * (255 - alpha))
                            / 255) as u8;
                    }
                    pixel[3] = 255;
                }
            }
            let offset = ((y * DISPLAY_SIZE + x) * 4) as usize;
            pixels[offset..offset + 4].copy_from_slice(&pixel);
        }
    }
    Ok(pixels)
}

pub fn display_image(pixels: Vec<u8>) -> Image {
    let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&pixels, DISPLAY_SIZE, DISPLAY_SIZE);
    Image::from_rgba8(buffer)
}
