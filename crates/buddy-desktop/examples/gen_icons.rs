//! Render `assets/icon.svg` to PNGs at multiple sizes and pack a `.ico`.
//!
//! Run from the repo root:
//!     cargo run --example gen_icons
//!
//! Output lands in `assets/icons/`.

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

const PNG_SIZES: &[u32] = &[16, 32, 48, 64, 128, 256, 512, 1024];
const ICO_SIZES: &[u32] = &[16, 32, 48, 64, 128, 256];

fn main() {
    let svg_path = PathBuf::from("../../assets/icon.svg");
    let svg_bytes = fs::read(&svg_path).expect("read assets/icon.svg");

    let opt = usvg::Options::default();
    let tree = usvg::Tree::from_data(&svg_bytes, &opt).expect("parse svg");
    let svg_size = tree.size();
    let svg_w = svg_size.width();
    let svg_h = svg_size.height();

    let out_dir = PathBuf::from("../../assets/icons");
    fs::create_dir_all(&out_dir).expect("create assets/icons");

    for &size in PNG_SIZES {
        let mut pixmap = tiny_skia::Pixmap::new(size, size).expect("alloc pixmap");
        let scale = size as f32 / svg_w.max(svg_h);
        let transform = tiny_skia::Transform::from_scale(scale, scale);
        resvg::render(&tree, transform, &mut pixmap.as_mut());
        let path = out_dir.join(format!("icon-{}.png", size));
        pixmap.save_png(&path).expect("save png");
        println!("wrote {}", path.display());
    }

    let mut icon_dir = ico::IconDir::new(ico::ResourceType::Icon);
    for &size in ICO_SIZES {
        let png_path = out_dir.join(format!("icon-{}.png", size));
        let png = fs::read(&png_path).expect("read png for ico");
        let img = ico::IconImage::read_png(Cursor::new(png)).expect("decode png for ico");
        icon_dir
            .add_entry(ico::IconDirEntry::encode(&img).expect("encode ico entry"));
    }
    let ico_path = out_dir.join("icon.ico");
    let f = fs::File::create(&ico_path).expect("create ico file");
    icon_dir.write(f).expect("write ico");
    println!("wrote {}", ico_path.display());
}
