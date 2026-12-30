//! pixelforge - tiny local pixel-art tool for dark fantasy HTML Canvas games.
//! `pixelforge` / `pixelforge mcp`      -> MCP server on stdio
//! `pixelforge call <tool> <json|@file>` -> run one tool from the command line (images saved to work/out/cli_*.png)
mod atlas;
mod color;
mod config;
mod core;
mod import;
mod lock;
mod palette;
mod render;
mod sprite;

use base64::Engine;
use rmcp::{
    ErrorData, ServerHandler, ServiceExt,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
};
use std::sync::Arc;

#[derive(Clone)]
struct Forge {
    core: Arc<core::Core>,
    #[allow(dead_code)] // read by #[tool_handler]
    tool_router: ToolRouter<Self>,
}

fn res(r: anyhow::Result<core::Out>) -> Result<CallToolResult, ErrorData> {
    Ok(match r {
        Ok(o) => {
            let mut v = vec![ContentBlock::text(o.text)];
            for png in o.images {
                v.push(ContentBlock::image(
                    base64::engine::general_purpose::STANDARD.encode(png),
                    "image/png",
                ));
            }
            CallToolResult::success(v)
        }
        Err(e) => CallToolResult::error(vec![ContentBlock::text(format!("error: {e:#}"))]),
    })
}

#[tool_router]
impl Forge {
    fn new(core: core::Core) -> Self {
        Forge {
            core: Arc::new(core),
            tool_router: Self::tool_router(),
        }
    }

    #[tool(description = "List palettes (builtin 'dungeon' + custom ones).")]
    async fn palette_list(&self) -> Result<CallToolResult, ErrorData> {
        res(self.core.palette_list())
    }

    #[tool(
        description = "Show a palette: char -> color name -> hex table and a swatch image. Use the chars in grid rows."
    )]
    async fn palette_show(&self, Parameters(p): Parameters<core::PaletteShow>) -> Result<CallToolResult, ErrorData> {
        res(self.core.palette_show(p))
    }

    #[tool(
        description = "Define or update a custom palette (optionally extending a base palette). Each color: {name, hex, char}."
    )]
    async fn palette_define(
        &self,
        Parameters(p): Parameters<core::PaletteDefine>,
    ) -> Result<CallToolResult, ErrorData> {
        res(self.core.palette_define(p))
    }

    #[tool(
        description = "Create a new palette-indexed sprite (e.g. 16x16 icon, 24x24/32x32 monster, 32x32 tile). Optional live mirror x/y/xy, layers, anchor."
    )]
    async fn sprite_new(&self, Parameters(p): Parameters<core::SpriteNew>) -> Result<CallToolResult, ErrorData> {
        res(self.core.sprite_new(p))
    }

    #[tool(description = "List sprites in the work directory (newest first).")]
    async fn sprite_list(&self) -> Result<CallToolResult, ErrorData> {
        res(self.core.sprite_list())
    }

    #[tool(
        description = "Draw on a sprite layer with a list of ops (grid rows of palette chars, px, line, rect, ellipse, fill, dither, clear, replace, shift, flip, symmetrize, outline, shadow). Returns a 6x preview on a dungeon background."
    )]
    async fn sprite_draw(&self, Parameters(p): Parameters<core::SpriteDraw>) -> Result<CallToolResult, ErrorData> {
        res(self.core.sprite_draw(p))
    }

    #[tool(
        description = "Manage layers (same structure in every frame): list, add, remove, rename, show, hide, opacity, up, down, merge_down."
    )]
    async fn sprite_layers(&self, Parameters(p): Parameters<core::SpriteLayers>) -> Result<CallToolResult, ErrorData> {
        res(self.core.sprite_layers(p))
    }

    #[tool(
        description = "Manage animation frames: list, add (copy a frame), remove, flash (hit-flash copy in white/any color), duration, anim (name -> frame indices, e.g. idle/walk/attack/hit/open), anim_remove. Returns a frame strip preview."
    )]
    async fn sprite_frames(&self, Parameters(p): Parameters<core::SpriteFrames>) -> Result<CallToolResult, ErrorData> {
        res(self.core.sprite_frames(p))
    }

    #[tool(description = "Change sprite settings: mirror mode, anchor (pivot), notes.")]
    async fn sprite_meta(&self, Parameters(p): Parameters<core::SpriteMeta>) -> Result<CallToolResult, ErrorData> {
        res(self.core.sprite_meta(p))
    }

    #[tool(
        description = "Zoomed nearest-neighbor preview: one frame, all frames (strip) or 3x3 tiling; backgrounds dungeon/checker/game/#hex; optional pixel grid."
    )]
    async fn sprite_preview(
        &self,
        Parameters(p): Parameters<core::SpritePreview>,
    ) -> Result<CallToolResult, ErrorData> {
        res(self.core.sprite_preview(p))
    }

    #[tool(
        description = "Text dump of a frame (flattened or one layer) as rows of palette chars with coordinates - exact pixel state for precise edits."
    )]
    async fn sprite_show(&self, Parameters(p): Parameters<core::SpriteShow>) -> Result<CallToolResult, ErrorData> {
        res(self.core.sprite_show(p))
    }

    #[tool(
        description = "Copy a sprite to a new name or path (.pf.json), optionally recoloring (variants, finalizing into the game's asset source folder)."
    )]
    async fn sprite_copy(&self, Parameters(p): Parameters<core::SpriteCopy>) -> Result<CallToolResult, ErrorData> {
        res(self.core.sprite_copy(p))
    }

    #[tool(description = "Delete a sprite from the work directory.")]
    async fn sprite_delete(&self, Parameters(p): Parameters<core::SpriteName>) -> Result<CallToolResult, ErrorData> {
        res(self.core.sprite_delete(p))
    }

    #[tool(
        description = "Import an external image (e.g. AI generated): remove flat background, trim, fit into w x h with block-majority downsampling, quantize to the palette (optional color subset / dithering / outline). cells=[cols,rows] splits a sheet into animation frames; into=<sprite> appends frames."
    )]
    async fn image_import(&self, Parameters(p): Parameters<core::ImageImport>) -> Result<CallToolResult, ErrorData> {
        res(self.core.image_import(p))
    }

    #[tool(
        description = "Build a numbered comparison sheet (#1..#n) of sprites or raw images, with 1x/2x real-size strips; saves the PNG and returns it."
    )]
    async fn sheet_variants(
        &self,
        Parameters(p): Parameters<core::SheetVariants>,
    ) -> Result<CallToolResult, ErrorData> {
        res(self.core.sheet_variants(p))
    }

    #[tool(description = "Export a crisp PNG (one frame or a horizontal strip of all frames), optimized with oxipng.")]
    async fn export_png(&self, Parameters(p): Parameters<core::ExportPng>) -> Result<CallToolResult, ErrorData> {
        res(self.core.export_png(p))
    }

    #[tool(
        description = "Pack sprites/PNGs (or whole folders) into <atlas>.png + <atlas>.json (TexturePacker hash format: frames, animations, durations, pivot) and merge them into the game manifest."
    )]
    async fn atlas_pack(&self, Parameters(p): Parameters<core::AtlasPack>) -> Result<CallToolResult, ErrorData> {
        res(self.core.atlas_pack(p))
    }
}

#[tool_handler]
impl ServerHandler for Forge {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            "pixelforge: palette-indexed pixel art for a dark fantasy HTML Canvas game. Sprites live in the work dir as readable JSON \
             (rows of palette chars, '.' transparent). Typical flow: palette_show -> sprite_new -> sprite_draw (grid rows) -> outline/shadow -> \
             sprite_frames (idle/hit) -> sheet_variants -> atlas_pack into the game. AI images: image_import (bg removal, fit, palette). \
             File paths must lie in the work dir or the folders set in PIXELFORGE_ROOTS; others are refused.",
        )
    }
}

fn cli(core: core::Core, args: &[String]) -> anyhow::Result<()> {
    let tool = args
        .first()
        .ok_or_else(|| anyhow::anyhow!("usage: pixelforge call <tool> <json|@file>"))?;
    let raw = args.get(1).cloned().unwrap_or_else(|| "{}".into());
    let json = if let Some(f) = raw.strip_prefix('@') {
        std::fs::read_to_string(f)?
    } else {
        raw
    };
    let out = core.dispatch(tool, serde_json::from_str(&json)?)?;
    println!("{}", out.text);
    for (i, png) in out.images.iter().enumerate() {
        let p = core.home.join("out").join(format!("cli_{tool}_{i}.png"));
        std::fs::write(&p, png)?;
        println!("image: {}", p.display());
    }
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let core = core::Core::new(&config::Config::load())?;
    match args.first().map(String::as_str) {
        None | Some("mcp") => {
            let service = Forge::new(core).serve(rmcp::transport::stdio()).await?;
            service.waiting().await?;
        }
        Some("call") => {
            if let Err(e) = cli(core, &args[1..]) {
                eprintln!("error: {e:#}");
                std::process::exit(1);
            }
        }
        Some("--version") | Some("-V") => println!("pixelforge {}", env!("CARGO_PKG_VERSION")),
        Some(other) => {
            eprintln!("unknown command '{other}'. usage: pixelforge [mcp] | pixelforge call <tool> <json|@file>");
            std::process::exit(2);
        }
    }
    Ok(())
}
