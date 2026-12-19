#!/usr/bin/env python3
"""init — gera um README.md completo e estruturado (exclusivamente em inglês).

Cópia para CI do script ~/.local/bin/init, adaptada para chamar o Ollama
diretamente pela API HTTP (sem pi/claude) e validar o padrão antes de gravar.

Uso:
  init                    # gera README.md na raiz usando o Ollama
  init --no-ai            # sem IA: monta com dados detectados + GitDiagram
  init --repo OWNER/REPO  # repositório GitHub (metadados + diagrama GitDiagram)
  init --output FILE      # arquivo de saída (padrão: README.md na raiz)
  init --no-badge         # não inclui o badge de apoio nem cria o SVG
  init --model ID         # modelo do Ollama (padrão: readme-writer)
  init --ollama-url URL   # URL do Ollama (padrão: http://127.0.0.1:11434)
  init --require-ai       # falha se a IA não responder (sem fallback)
  init --help
"""
import json
import os
import re
import subprocess
import sys
import urllib.error
import urllib.request
from pathlib import Path

BADGE = ('<p align="right"><a href="https://raelales.com/apoiar" '
         'title="Support Rael Ales and his projects">'
         '<img src=".github/assets/support-en.svg" alt="Support me"></a></p>')

SVG = '''<svg xmlns="http://www.w3.org/2000/svg" width="156" height="40" viewBox="0 0 156 40" role="img" aria-label="Support me">
  <defs>
    <linearGradient id="apoio" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#1D4ED8"/>
      <stop offset="1" stop-color="#16A34A"/>
    </linearGradient>
  </defs>
  <rect width="156" height="40" rx="10" fill="url(#apoio)"/>
  <g transform="translate(14 9) scale(0.9167)" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
    <path d="M11 14h2a2 2 0 0 0 0-4h-3c-.6 0-1.1.2-1.4.6L3 16"/><path d="m14.45 13.39 5.05-4.694C20.196 8 21 6.85 21 5.75a2.75 2.75 0 0 0-4.797-1.837.276.276 0 0 1-.406 0A2.75 2.75 0 0 0 11 5.75c0 1.2.802 2.248 1.5 2.946L16 11.95"/><path d="m2 15 6 6"/><path d="m7 20 1.6-1.4c.3-.4.8-.6 1.4-.6h4c1.1 0 2.1-.4 2.8-1.2l4.6-4.4a1 1 0 0 0-2.75-2.91"/>
  </g>
  <text x="45" y="20" dominant-baseline="central" fill="#fff" font-family="'Segoe UI', system-ui, -apple-system, Roboto, Helvetica, Arial, sans-serif" font-size="15" font-weight="600">Support me</text>
</svg>
'''

IGNORE_DIRS = {".git", "node_modules", "vendor", "dist", "build", ".next", "target",
               ".venv", "venv", "__pycache__", ".idea", ".vscode", "coverage", ".cache"}
MANIFESTS = ["package.json", "pyproject.toml", "setup.py", "setup.cfg", "requirements.txt",
             "Cargo.toml", "go.mod", "Gemfile", "composer.json", "pom.xml", "build.gradle",
             "build.gradle.kts", "Makefile", "Dockerfile", "docker-compose.yml", "compose.yml",
             ".env.example", ".env.sample", "LICENSE", "LICENSE.md", "tsconfig.json",
             "pubspec.yaml", "CMakeLists.txt", "mix.exs"]
TEXT_EXT = {".py", ".js", ".ts", ".tsx", ".jsx", ".rs", ".go", ".rb", ".java", ".kt",
            ".c", ".h", ".cpp", ".cs", ".php", ".swift", ".sh", ".sql", ".html", ".css"}


def parse_args(argv):
    opts = {"ai": True, "badge": True, "repo": None, "output": None,
            "model": "readme-writer", "ollama_url": "http://127.0.0.1:11434",
            "require_ai": False}
    i = 0
    while i < len(argv):
        a = argv[i]
        if a in ("-h", "--help"):
            print(__doc__.strip())
            sys.exit(0)
        elif a == "--no-ai":
            opts["ai"] = False
        elif a == "--no-badge":
            opts["badge"] = False
        elif a == "--require-ai":
            opts["require_ai"] = True
        elif a in ("--repo", "--output", "--model", "--ollama-url"):
            if i + 1 >= len(argv):
                sys.exit(f"init: {a} exige um valor.")
            key = "ollama_url" if a == "--ollama-url" else a[2:]
            opts[key] = argv[i + 1]
            i += 1
        else:
            sys.exit(f"init: opção desconhecida: {a} (veja --help)")
        i += 1
    return opts


def repo_root():
    try:
        r = subprocess.run(["git", "rev-parse", "--show-toplevel"],
                           capture_output=True, text=True, timeout=10)
        if r.returncode == 0 and r.stdout.strip():
            return Path(r.stdout.strip())
    except Exception:
        pass
    return Path.cwd()


def parse_remote(root):
    try:
        r = subprocess.run(["git", "-C", str(root), "remote", "get-url", "origin"],
                           capture_output=True, text=True, timeout=10)
        url = r.stdout.strip()
    except Exception:
        url = ""
    m = re.search(r"github\.com[:/]+([^/]+)/([^/]+?)(?:\.git)?/?$", url)
    return (m.group(1), m.group(2)) if m else (None, None)


def list_files(root):
    try:
        r = subprocess.run(["git", "-C", str(root), "ls-files"],
                           capture_output=True, text=True, timeout=20)
        if r.returncode == 0 and r.stdout.strip():
            return r.stdout.splitlines()
    except Exception:
        pass
    out = []
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = [d for d in dirnames if d not in IGNORE_DIRS]
        for f in filenames:
            out.append(str(Path(dirpath, f).relative_to(root)))
            if len(out) >= 2000:
                return out
    return out


def make_tree(files, max_lines=90, max_depth=3):
    tree = {}
    for f in files:
        parts = Path(f).parts
        node = tree
        for p in parts[:max_depth]:
            node = node.setdefault(p, {})
    lines = []

    def walk(node, prefix, depth):
        items = sorted(node.items(), key=lambda kv: (bool(kv[1]), kv[0].lower()))
        for idx, (name, child) in enumerate(items):
            if len(lines) >= max_lines:
                return
            last = idx == len(items) - 1
            mark = "└── " if last else "├── "
            lines.append(f"{prefix}{mark}{name}{'/' if child else ''}")
            if child:
                walk(child, prefix + ("    " if last else "│   "), depth + 1)

    walk(tree, "", 0)
    return "\n".join(lines)


def read_text(path, limit=3000):
    try:
        data = path.read_text(encoding="utf-8", errors="ignore")
    except Exception:
        return ""
    data = data.strip()
    return data if len(data) <= limit else data[:limit] + "\n… (truncated)"


def http_json(url, timeout=12):
    headers = {"User-Agent": "init-readme-generator"}
    token = os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN")
    if token and "api.github.com" in url:
        headers["Authorization"] = f"Bearer {token}"
    req = urllib.request.Request(url, headers=headers)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return json.loads(resp.read().decode("utf-8", "ignore"))
    except Exception:
        return None


def http_text(url, timeout=20):
    req = urllib.request.Request(url, headers={"User-Agent": "init-readme-generator"})
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return resp.read().decode("utf-8", "ignore")
    except Exception:
        return ""


def github_meta(owner, repo):
    if not owner or not repo:
        return {}
    d = http_json(f"https://api.github.com/repos/{owner}/{repo}")
    if not isinstance(d, dict):
        return {}
    lic = d.get("license") or {}
    return {
        "full_name": d.get("full_name"),
        "description": d.get("description"),
        "homepage": d.get("homepage"),
        "topics": d.get("topics") or [],
        "language": d.get("language"),
        "license": lic.get("spdx_id"),
        "stars": d.get("stargazers_count"),
        "default_branch": d.get("default_branch"),
        "url": d.get("html_url"),
    }


def load_gitdiagram(owner, repo):
    """Corpo do .md do GitDiagram (sem cabeçalho/patrocínio) e o Mermaid."""
    if not owner or not repo:
        return "", ""
    text = http_text(f"https://gitdiagram.com/{owner.lower()}/{repo.lower()}.md")
    if "```mermaid" not in text:
        return "", ""
    first = re.search(r"^## ", text, re.M)
    body = text[first.start():].strip() if first else text.strip()
    body = re.sub(r"^## Diagram \(Mermaid\)[ \t]*$", "## Diagram", body, flags=re.M)
    m = re.search(r"```mermaid\s*\n(.*?)\n```", body, re.S)
    mermaid = m.group(1).strip() if m else ""
    # Para o modelo em CPU, o contexto fica enxuto: overview + diagrama.
    if m:
        body = body[:m.end()].strip()
    return body, mermaid


def detect_name(root, fallback):
    pj = root / "package.json"
    if pj.exists():
        try:
            n = json.loads(pj.read_text(encoding="utf-8", errors="ignore")).get("name")
            if n:
                return str(n)
        except Exception:
            pass
    for fname, pattern in (("pyproject.toml", r'(?m)^\s*name\s*=\s*"([^"]+)"'),
                           ("Cargo.toml", r'(?ms)^\[package\].*?^\s*name\s*=\s*"([^"]+)"'),
                           ("go.mod", r'(?m)^module\s+(\S+)')):
        p = root / fname
        if p.exists():
            m = re.search(pattern, p.read_text(encoding="utf-8", errors="ignore"))
            if m:
                return m.group(1).strip().split("/")[-1]
    return fallback


def detect_description(root):
    pj = root / "package.json"
    if pj.exists():
        try:
            d = json.loads(pj.read_text(encoding="utf-8", errors="ignore")).get("description")
            if d:
                return str(d).strip()
        except Exception:
            pass
    for fname, pattern in (("pyproject.toml", r'(?m)^\s*description\s*=\s*"([^"]+)"'),
                           ("Cargo.toml", r'(?m)^\s*description\s*=\s*"([^"]+)"')):
        p = root / fname
        if p.exists():
            m = re.search(pattern, p.read_text(encoding="utf-8", errors="ignore"))
            if m:
                return m.group(1).strip()
    return ""


LANG_TEXT = {
    "scripts_hdr": ("Script", "Command"), "env_tbl": ("Variable", "Description"),
    "env_copy": "Copy `.env.example` to `.env` and fill in the values:",
    "overview": "Overview", "diagram": "Diagram", "structure": "Project structure",
    "requirements": "Requirements", "install": "Installation", "usage": "Usage",
    "config": "Configuration", "license": "License",
}


def detect_sections(root):
    """Seções determinísticas (instalação, uso, configuração, licença)."""
    T = LANG_TEXT
    files = set(list_files(root))
    out = {}
    pkg = None
    pj = root / "package.json"
    if pj.exists():
        try:
            pkg = json.loads(pj.read_text(encoding="utf-8", errors="ignore"))
        except Exception:
            pkg = None

    install, usage, reqs = [], [], []

    if pkg:
        if (root / "bun.lockb").exists() or (root / "bun.lock").exists():
            install.append("bun install")
        elif (root / "pnpm-lock.yaml").exists():
            install.append("pnpm install")
        elif (root / "yarn.lock").exists():
            install.append("yarn install")
        else:
            install.append("npm install")
        scripts = pkg.get("scripts") or {}
        if scripts:
            for name in list(scripts.keys())[:12]:
                usage.append((name, str(scripts[name])))
        if pkg.get("engines", {}).get("node"):
            reqs.append(f"Node.js {pkg['engines']['node']}")
        if pkg.get("packageManager"):
            reqs.append(f"Package manager: {pkg['packageManager']}")

    py_markers = any(f in files for f in ("pyproject.toml", "setup.py", "requirements.txt"))
    if py_markers:
        reqs.append("Python 3.10+" if (root / "pyproject.toml").exists() else "Python 3")
        if "requirements.txt" in files:
            install.append("pip install -r requirements.txt")
        else:
            install.append("pip install .")

    if (root / "Cargo.toml").exists():
        reqs.append("Rust (cargo)")
        install += ["cargo build --release"]
        usage.append(("run", "cargo run"))

    if (root / "go.mod").exists():
        reqs.append("Go")
        install.append("go mod download")
        usage += [("build", "go build ./..."), ("run", "go run .")]

    if (root / "Gemfile").exists():
        reqs.append("Ruby + Bundler")
        install.append("bundle install")

    if (root / "composer.json").exists():
        install.append("composer install")

    if (root / "Dockerfile").exists():
        name = re.sub(r"[^a-z0-9_.-]", "-", (pkg or {}).get("name") or root.name.lower())
        usage.append(("docker", f"docker build -t {name} ."))
    if (root / "docker-compose.yml").exists() or (root / "compose.yml").exists():
        usage.append(("compose", "docker compose up"))

    if (root / "Makefile").exists():
        try:
            mk = (root / "Makefile").read_text(encoding="utf-8", errors="ignore")
            targets = re.findall(r"^([A-Za-z0-9_.-]+):", mk, re.M)[:10]
            if targets:
                usage.append(("make", "make " + targets[0]))
        except Exception:
            pass

    if install:
        out["install"] = "```bash\n" + "\n".join(dict.fromkeys(install)) + "\n```"

    if pkg and (pkg.get("scripts") or {}):
        lines = ["```bash"]
        lines += [f"{cmd}  # {name}" for name, cmd in usage if name != "docker"][:3]
        lines += ["```", "", f"| {T['scripts_hdr'][0]} | {T['scripts_hdr'][1]} |", "|---|---|"]
        lines += [f"| `{name}` | `{cmd}` |" for name, cmd in usage]
        out["usage"] = "\n".join(lines)
    elif usage:
        lines = ["```bash"] + [cmd for _, cmd in usage[:8]] + ["```"]
        out["usage"] = "\n".join(lines)

    env_file = root / ".env.example"
    if not env_file.exists():
        env_file = root / ".env.sample"
    if env_file.exists():
        env_vars = []
        for line in env_file.read_text(encoding="utf-8", errors="ignore").splitlines():
            line = line.strip()
            if line and not line.startswith("#") and "=" in line:
                env_vars.append(line.split("=", 1)[0].strip())
        if env_vars:
            rows = [f"| {T['env_tbl'][0]} | {T['env_tbl'][1]} |", "|---|---|"]
            rows += [f"| `{v}` | |" for v in env_vars[:20]]
            out["config"] = (f"{T['env_copy']}\n\n```bash\n"
                             f"cp {env_file.name} .env\n```\n\n" + "\n".join(rows))

    if reqs:
        out["requirements"] = "\n".join(f"- {r}" for r in dict.fromkeys(reqs))
    return out


def detect_license(root):
    for name in ("LICENSE", "LICENSE.md", "LICENSE.txt", "COPYING"):
        p = root / name
        if p.exists():
            head = p.read_text(encoding="utf-8", errors="ignore")[:400]
            for lic in ("MIT", "Apache License 2.0", "GNU General Public License",
                        "GNU Affero General Public License", "BSD", "ISC", "Mozilla Public License"):
                if lic.lower() in head.lower():
                    return lic
            return name
    return None


def tree_diagram(files):
    """Mermaid simples a partir da árvore do projeto (fallback sem IA/GitDiagram)."""
    tops = sorted({Path(f).parts[0] for f in files if f})[:12]
    lines = ["flowchart TD", '  root["' + "Repository" + '"]']
    for i, t in enumerate(tops):
        nid = f"n{i}"
        label = t + ("/" if any(Path(f).parts[0] == t and len(Path(f).parts) > 1 for f in files) else "")
        safe = label.replace('"', "'")
        lines.append(f'  root --> {nid}["{safe}"]')
    return "\n".join(lines)


def build_prompt(ctx):
    if ctx["mermaid"]:
        diagram_note = (
            "Use the Mermaid diagram from the GitDiagram analysis verbatim "
            "(keep all lines, including click/classDef/class), inside a ```mermaid fence."
        )
    else:
        diagram_note = (
            "There is no pre-generated diagram. Create an accurate Mermaid flowchart "
            "(```mermaid) from the project structure and code context showing the main "
            "components and how they interact. Keep node labels short."
        )
    parts = [f"""You are an expert technical writer. Write the complete README.md for the project "{ctx['name']}" from scratch.

OUTPUT RULES
- Output ONLY the README.md Markdown content. No commentary before or after. Do not wrap the whole answer in a code fence.
- Write exclusively in English.
- Start with an H1 title.
- Use GitHub-flavored Markdown.
- Only state facts supported by the context below. If something is unknown, omit that section instead of guessing. Be concise, accurate and practical for someone seeing the project for the first time.
- Keep the README concise (target about 700-1000 words). Do not repeat long lists from the context.

REQUIRED SECTIONS (include those that apply; omit those without evidence)
1. Title and a one-paragraph description.
2. Features / main capabilities.
3. Architecture: a Mermaid flowchart diagram followed by a short explanation of the main components and how they connect. {diagram_note}
4. Project structure (compact tree).
5. Requirements.
6. Installation.
7. Usage (real commands from the manifests).
8. Configuration (environment variables, if any).
9. License (only if known).

CONTEXT

## Repository metadata
{ctx['meta_json']}

## GitDiagram analysis (authoritative for architecture)
{ctx['gitgraph_body'] or "(none)"}

## File list ({len(ctx['files'])} files shown)
{ctx['file_list']}

## Important files (truncated)
{ctx['manifests']}

## Existing README (may be outdated or incomplete; keep accurate facts)
{ctx['existing_readme'] or "(none)"}
"""]
    return "\n".join(parts)


def strip_wrapping(text):
    text = text.strip()
    m = re.match(r"^```(?:markdown|md)?\s*\n(.*)\n```\s*$", text, re.S)
    if m:
        text = m.group(1).strip()
    if not text.lstrip().startswith("#"):
        m = re.search(r"(?m)^#{1,2} .*$", text)
        if m:
            text = text[m.start():]
    return text.strip()


# Seções mínimas que o README gerado por IA precisa ter (o título H1 e o
# diagrama Mermaid são verificados separadamente).
REQUIRED_SECTIONS = {
    "Features": ("feature",),
    "Architecture": ("architecture",),
    "Project structure": ("structure",),
    "Requirements": ("requirement",),
    "Installation": ("install",),
    "Usage": ("usage", "how to use"),
}


def normalize_heading(text):
    import unicodedata
    folded = unicodedata.normalize("NFKD", text)
    return folded.encode("ascii", "ignore").decode("ascii").strip().lower()


def validate_readme(text):
    """Retorna a lista de problemas em relação ao padrão exigido."""
    errors = []
    if not re.match(r"^#\s+\S", text.lstrip()):
        errors.append("título H1 ausente no início")
    headings = [(m.start(), m.group(1).strip())
                for m in re.finditer(r"(?m)^##\s+(.+?)\s*$", text)]
    for required, keywords in REQUIRED_SECTIONS.items():
        if not any(any(k in normalize_heading(h) for k in keywords)
                   for _, h in headings):
            errors.append(f"seção obrigatória ausente: {required}")
    if not re.search(r"(?ms)^```mermaid\s*\n.*?\S.*?\n```\s*$", text):
        errors.append("bloco ```mermaid ausente ou vazio")
    else:
        arch = [(pos, h) for pos, h in headings
                if "architecture" in normalize_heading(h)]
        if arch:
            start = arch[0][0]
            nxt = next((pos for pos, _ in headings if pos > start), len(text))
            section = text[start:nxt]
            if "```mermaid" not in section:
                errors.append("diagrama Mermaid fora da seção Architecture")
    return errors


def correction_prompt(prompt, errors):
    sections = ", ".join(f"## {name}" for name in REQUIRED_SECTIONS)
    bullets = "\n".join(f"- {e}" for e in errors)
    return (prompt + "\n\nCORRECTION\nYour previous answer was rejected because:\n"
            f"{bullets}\n\nWrite the complete README.md again, in English, fixing all issues. "
            f"It MUST contain these H2 headings: {sections}, "
            "and a non-empty ```mermaid diagram inside the Architecture section. "
            "Output only the Markdown.")


def call_ollama(prompt, opts):
    url = opts["ollama_url"].rstrip("/") + "/api/chat"
    payload = {
        "model": opts["model"],
        "messages": [{"role": "user", "content": prompt}],
        "stream": True,
        "options": {"temperature": 0.2, "num_predict": 2048},
    }
    req = urllib.request.Request(
        url,
        data=json.dumps(payload).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    chunks, printed, final = [], False, {}
    try:
        with urllib.request.urlopen(req, timeout=900) as resp:
            for raw in resp:
                line = raw.decode("utf-8", "ignore").strip()
                if not line:
                    continue
                data = json.loads(line)
                if data.get("error"):
                    if printed:
                        print(file=sys.stderr)
                    print(f"init: ollama: {data['error']}", file=sys.stderr)
                    return None, None
                piece = (data.get("message") or {}).get("content") or ""
                if piece:
                    chunks.append(piece)
                    if len(chunks) % 25 == 0:
                        print(".", end="", file=sys.stderr, flush=True)
                        printed = True
                if data.get("done"):
                    final = data
                    break
        if printed:
            print(file=sys.stderr)
        if final:
            print(f"init: ollama: {final.get('eval_count', '?')} tokens gerados "
                  f"(prompt {final.get('prompt_eval_count', '?')} tokens)",
                  file=sys.stderr)
        out = "".join(chunks).strip()
        if not out:
            print("init: ollama respondeu sem conteúdo", file=sys.stderr)
            return None, None
        return out, "ollama"
    except urllib.error.HTTPError as exc:
        body = exc.read().decode("utf-8", "ignore").strip()[:500]
        print(f"init: ollama HTTP {exc.code}: {body}", file=sys.stderr)
    except Exception as exc:
        if printed:
            print(file=sys.stderr)
        print(f"init: ollama falhou: {exc}", file=sys.stderr)
    return None, None


def deterministic_readme(ctx, det, license_name):
    T = LANG_TEXT
    lines = []
    desc = (ctx["meta"].get("description") or ctx.get("desc") or "").strip()
    if not desc and ctx["gitgraph_body"]:
        m = re.search(r"^## Overview\s*\n\n(.*?)\n\n(?=Main entry points:|## )", ctx["gitgraph_body"], re.S | re.M)
        if m:
            desc = m.group(1).strip()
    if ctx["gitgraph_body"]:
        if desc:
            lines += [desc, ""]
        lines += [ctx["gitgraph_body"], ""]
    else:
        lines += [f"## {T['overview']}", "", desc or f"`{ctx['name']}` project.", ""]
        lines += [f"## {T['diagram']}", "", "```mermaid", tree_diagram(ctx["files"]), "```", ""]
    tree = make_tree(ctx["files"])
    if tree:
        lines += [f"## {T['structure']}", "", "```text", tree, "```", ""]
    for key, title in (("requirements", T["requirements"]), ("install", T["install"]),
                       ("usage", T["usage"]), ("config", T["config"])):
        if det.get(key):
            lines += [f"## {title}", "", det[key], ""]
    if license_name:
        lines += [f"## {T['license']}", "", license_name, ""]
    return "\n".join(lines).rstrip() + "\n"


def main():
    opts = parse_args(sys.argv[1:])
    root = repo_root()
    owner, repo = parse_remote(root)
    if opts["repo"]:
        if "/" not in opts["repo"]:
            sys.exit("init: --repo deve ser OWNER/REPO.")
        owner, repo = opts["repo"].split("/", 1)
    files = list_files(root)
    name = repo or detect_name(root, root.name)
    meta = github_meta(owner, repo)
    gitgraph_body, mermaid = load_gitdiagram(owner, repo)

    manifests_txt, budget = [], 6000
    for rel in MANIFESTS:
        p = root / rel
        if p.exists():
            chunk = read_text(p, 2000)
            if chunk and budget > 0:
                chunk = chunk[:budget]
                budget -= len(chunk)
                manifests_txt.append(f"### {rel}\n{chunk}")
    existing_readme = ""
    rd = root / "README.md"
    if rd.exists():
        existing_readme = read_text(rd, 3000)

    meta_json = json.dumps({k: v for k, v in meta.items() if v}, ensure_ascii=False, indent=2)
    ctx = {
        "root": root, "name": name, "owner": owner, "repo": repo, "files": files,
        "meta": meta, "meta_json": meta_json or "{}", "gitgraph_body": gitgraph_body,
        "mermaid": mermaid,
        "file_list": "\n".join(files[:120]) + ("\n…" if len(files) > 120 else ""),
        "manifests": "\n\n".join(manifests_txt) or "(none)",
        "existing_readme": existing_readme,
    }
    ctx["desc"] = detect_description(root)
    det = detect_sections(root)
    license_name = (meta.get("license") if meta.get("license") not in (None, "NOASSERTION") else None) \
        or detect_license(root)

    content = None
    used_ai = None
    ai_failed = False
    if opts["ai"]:
        prompt = build_prompt(ctx)
        for attempt in (1, 2):
            attempt_prompt = prompt if attempt == 1 else correction_prompt(
                prompt, validate_readme(content or ""))
            out, tool = call_ollama(attempt_prompt, opts)
            if not out:
                ai_failed = True
                break
            candidate = strip_wrapping(out)
            errors = validate_readme(candidate)
            if not errors:
                content = candidate
                used_ai = tool
                break
            content = candidate
            ai_failed = True
            print(f"init: tentativa {attempt} fora do padrão: " + "; ".join(errors),
                  file=sys.stderr)
        if content is not None and used_ai is None and opts["require_ai"]:
            sys.exit("init: README gerado pela IA não segue o padrão exigido.")
        if content is None and opts["require_ai"]:
            sys.exit("init: nenhuma IA respondeu (--require-ai).")
    if content is None or (used_ai is None and ai_failed and not opts["require_ai"]):
        content = deterministic_readme(ctx, det, license_name)
        used_ai = None

    if opts["badge"]:
        content = f"{BADGE}\n\n{content}"
        svg_path = root / ".github" / "assets" / "support-en.svg"
        if not svg_path.exists():
            svg_path.parent.mkdir(parents=True, exist_ok=True)
            svg_path.write_text(SVG, encoding="utf-8")
            print(f"init: ícone de apoio salvo em {svg_path}")

    dest = Path(opts["output"]) if opts["output"] else root / "README.md"
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(content.rstrip() + "\n", encoding="utf-8")
    src = f"via {used_ai}" if used_ai else "determinístico (sem IA)"
    if used_ai and opts.get("model"):
        src += f" (modelo {opts['model']})"
    print(f"init: README gerado em {dest} ({src})" + (" + GitDiagram" if gitgraph_body else ""))


if __name__ == "__main__":
    main()
