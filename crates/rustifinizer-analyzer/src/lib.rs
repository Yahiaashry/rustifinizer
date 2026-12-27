mod cpp;
mod js;
mod manifest;
mod python;

use rustifinizer_core::{
    to_snake_case, AssetFileIR, CodebaseIR, DependencyIR, ModuleIR, ProjectKind, ResponseKind,
    Result, RouteIR, RustifinizerError, SourceLanguage,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    "__pycache__",
    ".venv",
    "venv",
    "dist",
    "build",
    ".idea",
    ".vscode",
];

const ASSET_DIRS: &[&str] = &["static", "public", "templates"];

/// Recursively analyze a codebase at `root` and produce a language-agnostic `CodebaseIR`.
pub fn analyze_codebase(root: &Path) -> Result<CodebaseIR> {
    if !root.exists() {
        return Err(RustifinizerError::new(
            "PATH_NOT_FOUND",
            format!("Path does not exist: {}", root.display()),
        ));
    }
    if !root.is_dir() {
        return Err(RustifinizerError::new(
            "NOT_A_DIRECTORY",
            format!("Path is not a directory: {}", root.display()),
        ));
    }

    let project_name = root
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty() && *s != ".")
        .map(|s| s.to_string())
        .or_else(|| {
            fs::canonicalize(root)
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
        })
        .unwrap_or_else(|| "project".to_string());

    let root_path = root.to_string_lossy().replace('\\', "/");

    let mut files = Vec::new();
    walk_dir(root, &mut files)?;
    files.sort();

    let mut modules: Vec<ModuleIR> = Vec::new();
    let mut assets: Vec<AssetFileIR> = Vec::new();
    let mut dependencies: Vec<DependencyIR> = Vec::new();
    let mut language_breakdown: BTreeMap<String, usize> = BTreeMap::new();
    let mut language_lines: BTreeMap<SourceLanguage, usize> = BTreeMap::new();
    let mut manifest_names: BTreeSet<String> = BTreeSet::new();
    let mut total_files = 0usize;
    let mut total_lines = 0usize;

    for path in files {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");

        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        total_files += 1;

        // 1. Manifest files
        if manifest::is_manifest_file(file_name) {
            manifest_names.insert(file_name.to_ascii_lowercase());
            if let Ok(content) = fs::read_to_string(&path) {
                total_lines += content.lines().count();
                let mut parsed = manifest::parse_manifest(file_name, &rel, &content);
                dependencies.append(&mut parsed);
            }
            continue;
        }

        // 2. Static assets & templates
        let in_asset_dir = is_in_asset_dir(&rel);
        if is_asset_extension(&ext) || (in_asset_dir && is_static_dir_asset_ext(&ext)) {
            let size_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let kind = asset_kind(&ext, in_asset_dir);
            if is_text_asset_ext(&ext) {
                if let Ok(content) = fs::read_to_string(&path) {
                    total_lines += content.lines().count();
                }
            }
            let lang = SourceLanguage::from_extension(&ext);
            if !matches!(lang, SourceLanguage::Unknown(_)) {
                *language_breakdown
                    .entry(lang.as_str().to_string())
                    .or_insert(0) += 1;
            }
            assets.push(AssetFileIR {
                relative_path: rel,
                kind,
                size_bytes,
            });
            continue;
        }

        // 3. Source code modules
        let lang = SourceLanguage::from_extension(&ext);
        if matches!(lang, SourceLanguage::Unknown(_)) {
            continue;
        }

        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };
        let line_count = source.lines().count();
        total_lines += line_count;

        *language_breakdown
            .entry(lang.as_str().to_string())
            .or_insert(0) += 1;
        *language_lines.entry(lang.clone()).or_insert(0) += line_count.max(1);

        let module_name = derive_module_name(&rel);

        let module = match lang {
            SourceLanguage::Python => python::parse_python(&rel, &module_name, &source),
            SourceLanguage::Cpp | SourceLanguage::C => {
                cpp::parse_cpp(&rel, &module_name, lang, &source)
            }
            SourceLanguage::JavaScript | SourceLanguage::TypeScript => {
                js::parse_js(&rel, &module_name, lang, &source)
            }
            other => parse_generic_module(&rel, &module_name, other, &source),
        };

        modules.push(module);
    }

    let routes: Vec<RouteIR> = modules.iter().flat_map(|m| m.routes.clone()).collect();
    let primary_language = determine_primary_language(&language_lines, &language_breakdown);
    let detected_frameworks = detect_frameworks(&dependencies, &modules, &manifest_names);
    let project_kind = determine_project_kind(&primary_language, &modules, &routes, &assets);

    Ok(CodebaseIR {
        project_name,
        root_path,
        primary_language,
        project_kind,
        detected_frameworks,
        language_breakdown,
        modules,
        assets,
        dependencies,
        routes,
        total_files,
        total_lines,
    })
}

fn walk_dir(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let mut entries: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        entries.push(entry.path());
    }
    entries.sort();

    for path in entries {
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if SKIP_DIRS.contains(&name) {
                continue;
            }
            walk_dir(&path, out)?;
        } else if path.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

fn is_in_asset_dir(rel_path: &str) -> bool {
    rel_path.split('/').any(|seg| {
        let lower = seg.to_ascii_lowercase();
        ASSET_DIRS.contains(&lower.as_str())
    })
}

fn is_asset_extension(ext: &str) -> bool {
    matches!(
        ext,
        "html"
            | "htm"
            | "jinja"
            | "jinja2"
            | "j2"
            | "ejs"
            | "css"
            | "scss"
            | "sass"
            | "svg"
            | "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "ico"
            | "woff"
            | "woff2"
            | "ttf"
            | "eot"
    )
}

fn is_static_dir_asset_ext(ext: &str) -> bool {
    is_asset_extension(ext) || matches!(ext, "js" | "mjs" | "json" | "xml" | "txt" | "map")
}

fn is_text_asset_ext(ext: &str) -> bool {
    matches!(
        ext,
        "html" | "htm" | "jinja" | "jinja2" | "j2" | "ejs" | "css" | "scss" | "sass" | "svg" | "js" | "json" | "txt" | "xml"
    )
}

fn asset_kind(ext: &str, in_asset_dir: bool) -> String {
    match ext {
        "html" | "htm" => "html".to_string(),
        "jinja" | "jinja2" | "j2" | "ejs" => "template".to_string(),
        "css" | "scss" | "sass" => "css".to_string(),
        "svg" => "svg".to_string(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "ico" => "image".to_string(),
        "woff" | "woff2" | "ttf" | "eot" => "font".to_string(),
        "js" | "mjs" => "script".to_string(),
        _ if in_asset_dir => "static".to_string(),
        _ => "asset".to_string(),
    }
}

fn derive_module_name(rel_path: &str) -> String {
    let without_ext = rel_path
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(rel_path);
    let normalized = without_ext
        .trim_end_matches("/__init__")
        .trim_end_matches("/index");
    let segment = normalized.replace('/', "_");
    to_snake_case(&segment)
}

fn parse_generic_module(
    relative_path: &str,
    module_name: &str,
    language: SourceLanguage,
    source: &str,
) -> ModuleIR {
    let is_entrypoint = match language {
        SourceLanguage::Go => source.contains("func main("),
        SourceLanguage::Rust => source.contains("fn main("),
        _ => false,
    };
    ModuleIR {
        relative_path: relative_path.to_string(),
        module_name: module_name.to_string(),
        language,
        line_count: source.lines().count(),
        imports: Vec::new(),
        structs: Vec::new(),
        functions: Vec::new(),
        constants: Vec::new(),
        routes: Vec::new(),
        is_entrypoint,
        raw_source: source.to_string(),
    }
}

fn determine_primary_language(
    language_lines: &BTreeMap<SourceLanguage, usize>,
    language_breakdown: &BTreeMap<String, usize>,
) -> SourceLanguage {
    // Prefer programming languages over markup/stylesheets
    let best_code = language_lines
        .iter()
        .filter(|(lang, _)| {
            !matches!(
                lang,
                SourceLanguage::Html | SourceLanguage::Css | SourceLanguage::Unknown(_)
            )
        })
        .max_by_key(|(_, &lines)| lines)
        .map(|(lang, _)| lang.clone());

    if let Some(lang) = best_code {
        return lang;
    }

    if let Some((name, _)) = language_breakdown.iter().max_by_key(|(_, &c)| c) {
        return match name.as_str() {
            "html" => SourceLanguage::Html,
            "css" => SourceLanguage::Css,
            other => SourceLanguage::Unknown(other.to_string()),
        };
    }

    SourceLanguage::Unknown("unknown".to_string())
}

fn detect_frameworks(
    dependencies: &[DependencyIR],
    modules: &[ModuleIR],
    manifest_names: &BTreeSet<String>,
) -> Vec<String> {
    let mut frameworks = BTreeSet::new();

    if manifest_names.contains("cmakelists.txt") {
        frameworks.insert("cmake".to_string());
    }
    if manifest_names.contains("makefile") || manifest_names.contains("gnumakefile") {
        frameworks.insert("make".to_string());
    }

    let known_deps: &[(&str, &str)] = &[
        ("flask", "flask"),
        ("fastapi", "fastapi"),
        ("django", "django"),
        ("starlette", "starlette"),
        ("aiohttp", "aiohttp"),
        ("tornado", "tornado"),
        ("pytest", "pytest"),
        ("sqlalchemy", "sqlalchemy"),
        ("pydantic", "pydantic"),
        ("uvicorn", "uvicorn"),
        ("express", "express"),
        ("fastify", "fastify"),
        ("koa", "koa"),
        ("@nestjs/core", "nestjs"),
        ("next", "nextjs"),
        ("react", "react"),
        ("vue", "vue"),
        ("svelte", "svelte"),
        ("jest", "jest"),
        ("vitest", "vitest"),
        ("mocha", "mocha"),
        ("prisma", "prisma"),
        ("mongoose", "mongoose"),
        ("socket.io", "socket.io"),
        ("boost", "boost"),
        ("qt5", "qt"),
        ("qt6", "qt"),
        ("sdl2", "sdl2"),
        ("gtest", "gtest"),
        ("catch2", "catch2"),
        ("opencv", "opencv"),
        ("gin-gonic/gin", "gin"),
        ("labstack/echo", "echo"),
        ("gofiber/fiber", "fiber"),
    ];

    for dep in dependencies {
        let lower = dep.name.to_ascii_lowercase();
        for &(needle, fw) in known_deps {
            if lower == needle || lower.contains(needle) {
                frameworks.insert(fw.to_string());
            }
        }
    }

    let known_imports: &[(&str, &str)] = &[
        ("flask", "flask"),
        ("fastapi", "fastapi"),
        ("django", "django"),
        ("pytest", "pytest"),
        ("sqlalchemy", "sqlalchemy"),
        ("pydantic", "pydantic"),
        ("express", "express"),
        ("fastify", "fastify"),
        ("koa", "koa"),
        ("react", "react"),
        ("gtest/gtest.h", "gtest"),
        ("catch2/", "catch2"),
        ("boost/", "boost"),
        ("sdl2/", "sdl2"),
        ("opencv2/", "opencv"),
    ];

    for m in modules {
        for imp in &m.imports {
            let lower = imp.to_ascii_lowercase();
            for &(needle, fw) in known_imports {
                if lower == needle || lower.starts_with(needle) {
                    frameworks.insert(fw.to_string());
                }
            }
        }
    }

    frameworks.into_iter().collect()
}

fn determine_project_kind(
    primary_language: &SourceLanguage,
    modules: &[ModuleIR],
    routes: &[RouteIR],
    assets: &[AssetFileIR],
) -> ProjectKind {
    let has_routes = !routes.is_empty();
    let has_html_or_css_assets = assets
        .iter()
        .any(|a| matches!(a.kind.as_str(), "html" | "css" | "template"))
        || routes
            .iter()
            .any(|r| r.response_kind == ResponseKind::Html || r.template_or_asset.is_some());
    let has_entrypoint = modules.iter().any(|m| m.is_entrypoint);

    if has_routes && has_html_or_css_assets {
        ProjectKind::FullstackWebsite
    } else if has_routes {
        ProjectKind::WebService
    } else if matches!(primary_language, SourceLanguage::Cpp | SourceLanguage::C) && has_entrypoint
    {
        ProjectKind::SystemsEngine
    } else if has_entrypoint {
        ProjectKind::CliApplication
    } else {
        ProjectKind::Library
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static TEST_COUNTER: AtomicUsize = AtomicUsize::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "rustifinizer_analyzer_test_{}_{}_{}",
                std::process::id(),
                id,
                label
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }

        fn write(&self, rel: &str, content: &str) {
            let full = self.path.join(rel);
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent).expect("create parent dir");
            }
            fs::write(full, content).expect("write test file");
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn analyzes_python_flask_fullstack_project() {
        let dir = TempDir::new("flask_fullstack");
        dir.write(
            "requirements.txt",
            "flask==3.0.2\npytest>=8.0\n# comment\n-r dev.txt\nuvicorn[standard]>=0.29\n",
        );
        dir.write(
            "pyproject.toml",
            r#"
[project]
name = "demo"
dependencies = [
    "pydantic>=2.5",
    "sqlalchemy==2.0.0",
]
"#,
        );
        dir.write(
            "app.py",
            r#"
from flask import Flask, render_template, jsonify, redirect
import os

MAX_ITEMS: int = 100
APP_TITLE = "Demo"

class BaseModel:
    pass

class User(BaseModel):
    """Represents a registered user."""
    id: int
    email: str = "anon@example.com"

    def __init__(self, id: int, name: str):
        self.id = id
        self.name = name

    def display(self) -> str:
        return f"{self.name} <{self.email}>"

app = Flask(__name__)

@app.route("/")
def index():
    return render_template("index.html", title=APP_TITLE)

@app.route("/api/users", methods=["GET", "POST"])
def users_api(limit: int = 10) -> dict:
    return jsonify({"users": [], "limit": limit})

@app.get("/old")
def old_route():
    return redirect("/")

if __name__ == "__main__":
    app.run(debug=True)
"#,
        );
        dir.write("templates/index.html", "<html><body>Hello</body></html>\n");
        dir.write("static/style.css", "body { color: black; }\n");
        dir.write("static/logo.png", "PNGDATA");
        // Skipped directories should never be walked
        dir.write(".git/config", "[core]\n");
        dir.write("__pycache__/app.cpython-312.pyc", "binary");
        dir.write(".venv/lib/site.py", "def ignored():\n    pass\n");

        let ir = analyze_codebase(&dir.path).expect("analyze flask project");

        assert_eq!(ir.primary_language, SourceLanguage::Python);
        assert_eq!(ir.project_kind, ProjectKind::FullstackWebsite);
        assert!(ir.detected_frameworks.contains(&"flask".to_string()));
        assert!(ir.detected_frameworks.contains(&"pytest".to_string()));
        assert!(ir.detected_frameworks.contains(&"pydantic".to_string()));
        assert!(ir.detected_frameworks.contains(&"sqlalchemy".to_string()));

        // Dependencies from both requirements.txt and pyproject.toml
        assert!(ir.dependencies.iter().any(|d| d.name == "flask" && d.version.as_deref() == Some("==3.0.2")));
        assert!(ir.dependencies.iter().any(|d| d.name == "uvicorn" && d.ecosystem == "pypi"));
        assert!(ir.dependencies.iter().any(|d| d.name == "pydantic"));

        // Only app.py should be parsed as a Python module (.venv skipped)
        assert_eq!(ir.modules.len(), 1);
        let app_mod = &ir.modules[0];
        assert!(app_mod.is_entrypoint);
        assert!(app_mod.imports.contains(&"flask".to_string()));
        assert!(app_mod.imports.contains(&"os".to_string()));

        // Constants
        assert!(app_mod.constants.iter().any(|c| c.name == "MAX_ITEMS" && c.source_type.as_deref() == Some("int")));
        assert!(app_mod.constants.iter().any(|c| c.name == "APP_TITLE"));

        // Structs / Classes
        let user = app_mod.structs.iter().find(|s| s.name == "User").expect("User class");
        assert_eq!(user.base_types, vec!["BaseModel".to_string()]);
        assert_eq!(user.doc.as_deref(), Some("Represents a registered user."));
        assert!(user.fields.iter().any(|f| f.name == "id" && f.source_type.as_deref() == Some("int")));
        assert!(user.fields.iter().any(|f| f.name == "email" && f.default_value.as_deref() == Some("\"anon@example.com\"")));
        assert!(user.fields.iter().any(|f| f.name == "name"));
        assert_eq!(user.methods.len(), 2);

        // Routes (1 for /, 2 for /api/users GET+POST, 1 for /old)
        assert_eq!(ir.routes.len(), 4);
        let idx_route = ir.routes.iter().find(|r| r.path == "/").unwrap();
        assert_eq!(idx_route.method, "GET");
        assert_eq!(idx_route.response_kind, ResponseKind::Html);
        assert_eq!(idx_route.template_or_asset.as_deref(), Some("index.html"));

        let api_post = ir.routes.iter().find(|r| r.path == "/api/users" && r.method == "POST").unwrap();
        assert_eq!(api_post.response_kind, ResponseKind::Json);

        let old_route = ir.routes.iter().find(|r| r.path == "/old").unwrap();
        assert_eq!(old_route.response_kind, ResponseKind::Redirect);

        // Assets
        assert_eq!(ir.assets.len(), 3);
        assert!(ir.assets.iter().any(|a| a.relative_path == "templates/index.html" && a.kind == "html"));
        assert!(ir.assets.iter().any(|a| a.relative_path == "static/style.css" && a.kind == "css"));
        assert!(ir.assets.iter().any(|a| a.relative_path == "static/logo.png" && a.kind == "image"));
    }

    #[test]
    fn analyzes_fastapi_web_service() {
        let dir = TempDir::new("fastapi_service");
        dir.write(
            "api.py",
            r#"
from fastapi import APIRouter

router = APIRouter()

@router.get("/health")
async def health_check() -> dict:
    return {"status": "ok"}

@router.delete("/items/{item_id}")
async def delete_item(item_id: int) -> str:
    return "deleted"
"#,
        );

        let ir = analyze_codebase(&dir.path).expect("analyze fastapi");
        assert_eq!(ir.primary_language, SourceLanguage::Python);
        assert_eq!(ir.project_kind, ProjectKind::WebService);
        assert!(ir.detected_frameworks.contains(&"fastapi".to_string()));
        assert_eq!(ir.routes.len(), 2);

        let health = ir.routes.iter().find(|r| r.path == "/health").unwrap();
        assert_eq!(health.response_kind, ResponseKind::Json);
        assert_eq!(health.method, "GET");

        let del = ir.routes.iter().find(|r| r.path == "/items/{item_id}").unwrap();
        assert_eq!(del.method, "DELETE");
        assert_eq!(del.response_kind, ResponseKind::Text);

        let func = ir.modules[0].functions.iter().find(|f| f.name == "delete_item").unwrap();
        assert!(func.is_async);
        assert_eq!(func.params.len(), 1);
        assert_eq!(func.params[0].name, "item_id");
        assert_eq!(func.params[0].source_type.as_deref(), Some("int"));
    }

    #[test]
    fn analyzes_cpp_systems_engine() {
        let dir = TempDir::new("cpp_engine");
        dir.write(
            "CMakeLists.txt",
            r#"
cmake_minimum_required(VERSION 3.20)
project(physics_engine)
find_package(Boost 1.80 REQUIRED)
find_package(SDL2 REQUIRED)
"#,
        );
        dir.write("Makefile", "LDFLAGS = -lpthread -lm\n");
        dir.write(
            "src/engine.cpp",
            r#"
#include <iostream>
#include "engine.hpp"

#define MAX_BODIES 1024
constexpr double GRAVITY = 9.81;

class Body {
private:
    double mass = 1.0;
public:
    double x;
    double y;

    double momentum(double vx) {
        return mass * vx;
    }
};

double compute_energy(double m, double v = 0.0) {
    return 0.5 * m * v * v;
}

int main(int argc, char** argv) {
    std::cout << "Running engine" << std::endl;
    return 0;
}
"#,
        );
        dir.write("build/temp.cpp", "int ignored() { return 0; }\n");

        let ir = analyze_codebase(&dir.path).expect("analyze cpp");
        assert_eq!(ir.primary_language, SourceLanguage::Cpp);
        assert_eq!(ir.project_kind, ProjectKind::SystemsEngine);
        assert!(ir.detected_frameworks.contains(&"cmake".to_string()));
        assert!(ir.detected_frameworks.contains(&"make".to_string()));
        assert!(ir.detected_frameworks.contains(&"boost".to_string()));
        assert!(ir.detected_frameworks.contains(&"sdl2".to_string()));
        assert!(ir.dependencies.iter().any(|d| d.name == "pthread" && d.ecosystem == "make"));

        assert_eq!(ir.modules.len(), 1);
        let m = &ir.modules[0];
        assert!(m.is_entrypoint);
        assert!(m.imports.contains(&"iostream".to_string()));
        assert!(m.imports.contains(&"engine.hpp".to_string()));
        assert!(m.constants.iter().any(|c| c.name == "MAX_BODIES" && c.value == "1024"));
        assert!(m.constants.iter().any(|c| c.name == "GRAVITY" && c.value == "9.81"));

        let body = m.structs.iter().find(|s| s.name == "Body").expect("Body class");
        assert_eq!(body.fields.len(), 3);
        assert_eq!(body.methods.len(), 1);
        assert_eq!(body.methods[0].name, "momentum");
        assert!(body.methods[0].is_public);

        assert!(m.functions.iter().any(|f| f.name == "compute_energy" && f.params.len() == 2));
        assert!(m.functions.iter().any(|f| f.name == "main"));
    }

    #[test]
    fn analyzes_js_express_app() {
        let dir = TempDir::new("express_app");
        dir.write(
            "package.json",
            r#"{
  "name": "express-demo",
  "dependencies": {
    "express": "^4.19.0"
  },
  "devDependencies": {
    "vitest": "^1.4.0"
  }
}"#,
        );
        dir.write(
            "server.js",
            r#"
const express = require('express');
import path from 'path';

const PORT = 3000;

export class Store extends BaseStore {
  count = 0;

  constructor(name) {
    this.name = name;
  }

  async getAll() {
    return [];
  }
}

export async function loadData(id = 1) {
  return id;
}

export const formatTitle = (s) => s.toUpperCase();

const app = express();

app.get('/api/items', (req, res) => {
  res.json({ items: [] });
});

app.post('/api/items', (req, res) => {
  res.send('created');
});

app.get('/home', (req, res) => {
  res.render('home.ejs');
});

app.get('/download', (req, res) => {
  res.sendFile(path.join(__dirname, 'public', 'report.pdf'));
});

app.listen(PORT, () => {
  console.log('listening');
});
"#,
        );
        dir.write("public/index.html", "<h1>Welcome</h1>");
        dir.write("node_modules/express/index.js", "function ignored() {}");

        let ir = analyze_codebase(&dir.path).expect("analyze express");
        assert_eq!(ir.primary_language, SourceLanguage::JavaScript);
        assert_eq!(ir.project_kind, ProjectKind::FullstackWebsite);
        assert!(ir.detected_frameworks.contains(&"express".to_string()));
        assert!(ir.detected_frameworks.contains(&"vitest".to_string()));
        assert_eq!(ir.modules.len(), 1);

        let m = &ir.modules[0];
        assert!(m.is_entrypoint);
        assert!(m.imports.contains(&"express".to_string()));
        assert!(m.imports.contains(&"path".to_string()));
        assert!(m.constants.iter().any(|c| c.name == "PORT" && c.value == "3000"));

        let store = m.structs.iter().find(|s| s.name == "Store").expect("Store class");
        assert_eq!(store.base_types, vec!["BaseStore".to_string()]);
        assert!(store.fields.iter().any(|f| f.name == "count"));
        assert!(store.fields.iter().any(|f| f.name == "name"));
        assert_eq!(store.methods.len(), 2);

        assert!(m.functions.iter().any(|f| f.name == "loadData" && f.is_async));
        assert!(m.functions.iter().any(|f| f.name == "formatTitle" && f.is_public));

        assert_eq!(ir.routes.len(), 4);
        let json_r = ir.routes.iter().find(|r| r.path == "/api/items" && r.method == "GET").unwrap();
        assert_eq!(json_r.response_kind, ResponseKind::Json);

        let post_r = ir.routes.iter().find(|r| r.path == "/api/items" && r.method == "POST").unwrap();
        assert_eq!(post_r.response_kind, ResponseKind::Text);

        let html_r = ir.routes.iter().find(|r| r.path == "/home").unwrap();
        assert_eq!(html_r.response_kind, ResponseKind::Html);
        assert_eq!(html_r.template_or_asset.as_deref(), Some("home.ejs"));

        let file_r = ir.routes.iter().find(|r| r.path == "/download").unwrap();
        assert_eq!(file_r.response_kind, ResponseKind::StaticFile);
        assert_eq!(file_r.template_or_asset.as_deref(), Some("report.pdf"));
    }

    #[test]
    fn parses_go_mod_and_classifies_cli_and_library() {
        let cli_dir = TempDir::new("py_cli");
        cli_dir.write(
            "cli.py",
            "def run():\n    print('hi')\n\nif __name__ == '__main__':\n    run()\n",
        );
        let cli_ir = analyze_codebase(&cli_dir.path).expect("analyze cli");
        assert_eq!(cli_ir.project_kind, ProjectKind::CliApplication);

        let lib_dir = TempDir::new("go_lib");
        lib_dir.write(
            "go.mod",
            "module example.com/demo\n\nrequire (\n\tgithub.com/gin-gonic/gin v1.9.1\n)\n",
        );
        lib_dir.write("util.go", "package demo\nfunc Add(a, b int) int { return a + b }\n");
        let lib_ir = analyze_codebase(&lib_dir.path).expect("analyze go lib");
        assert_eq!(lib_ir.primary_language, SourceLanguage::Go);
        assert_eq!(lib_ir.project_kind, ProjectKind::Library);
        assert!(lib_ir.dependencies.iter().any(|d| d.name == "github.com/gin-gonic/gin" && d.ecosystem == "go"));
        assert!(lib_ir.detected_frameworks.contains(&"gin".to_string()));
    }

    #[test]
    fn returns_error_on_invalid_root() {
        let missing = Path::new("this_path_definitely_does_not_exist_rustifinizer");
        assert!(analyze_codebase(missing).is_err());
    }
}
