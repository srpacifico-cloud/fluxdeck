#!/usr/bin/env python3
"""Marca os textos em português do JavaScript com _t("...").

Uso:  tools/wrap_i18n.py <arquivo.js> [--apply]      |      tools/wrap_i18n.py --selftest

Cada FRASE COMPLETA vira uma chave só (a ordem das palavras muda de idioma para idioma):
  - string inteira                      "Salvo."                      -> _t("Salvo.")
  - texto entre tags HTML (com variáveis e tags inline dentro)
        <p>Abra <b>${url}</b> e digite</p>   ->  <p>${_t("Abra <b>{url}</b> e digite", { url })}</p>
  - atributos title/placeholder/alt/aria-label
  - "Texto: " + variavel                 ->  _t("Texto: {v}", { v: variavel })   (erros passam por tm())
Sem --apply só relata. O que não for seguro de converter é LISTADO (tipo MANUAL / CONCAT / ESPECIAL)."""
import json
import re
import sys

KEYWORDS_BEFORE_REGEX = {"return", "typeof", "case", "in", "of", "delete", "void", "throw", "new", "else", "do"}
INLINE_TAGS = {"b", "strong", "i", "em", "code", "u", "small", "span", "br", "kbd", "mark", "sub", "sup"}
ERR_NAMES = {"e", "err", "error", "payload", "msg", "ex"}
SKIP_EXACT = {
    "Escape", "Enter", "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Shift", "Tab", "Backspace", "Delete", "GET", "POST", "PUT", "DELETE",
    "Content-Type", "Authorization", "MiB", "GiB", "MiB/s", "KiB", "GB", "MB", "OK", "TV", "IMDb", "TMDB", "DeepL", "Google", "Claude", "Gemini", "GPT",
    "Gpt", "Deepseek", "DeepSeek", "Ollama", "Trakt", "Cinemeta", "OpenSubtitles", "FluxDeck", "mpv", "Magnet", "Stremio", "Torrentio", "Chromecast",
    "DLNA", "MPRIS", "SxEx", "PKCE", "JSON", "SRT", "ASS", "UTF-8", "Streams", "URL", "ID", "Client ID", "Client Secret", "use strict", "VA-API", "NVDEC",
    "NO_MEDIA_PRESENT", "PAUSED_PLAYBACK", "PLAYING", "BUFFERING", "PAUSED", "IDLE", "STOPPED",
    "Português", "English", "Español", "Français", "Deutsch", "Italiano", "Português (Brasil)", "Nederlands", "Svenska", "Norsk", "Dansk", "Suomi",
    "Čeština", "Magyar", "Polski", "Türkçe", "Română", "Українська", "Bahasa Indonesia", "Tiếng Việt",
}
ATTRS = ("title", "placeholder", "alt", "aria-label")


def is_ui_text(s):
    t = re.sub(r"\{\w+\}", " ", s)
    t = re.sub(r"<[^>]*>", " ", t).strip()
    if t in SKIP_EXACT or len(t) < 2:
        return False
    if not re.search(r"[A-Za-zÀ-ÿ]{3}", t):
        return False
    if re.search(r"^(https?|stremio|magnet):|^[#.\[/~&]|=>|^\w+\(|\\[nrt]", t):
        return False
    if re.fullmatch(r"[a-z][a-z0-9_.:\-]*", t) or re.fullmatch(r"[a-z]+(-[a-z0-9]+)+", t):
        return False
    if re.fullmatch(r"[A-Za-z]+[A-Z][A-Za-z]*", t) and " " not in t and not re.search(r"[À-ÿ]", t):
        return False
    if re.fullmatch(r"[\w.\-/:%#,;()=@+]+", t) and not re.search(r"[À-ÿ]", t) and " " not in t and not t[0].isupper():
        return False
    return True


def simple_expr(code):
    """Expressão que pode virar parâmetro: sem crases, ternário, setas, nem marcação HTML."""
    c = code.strip()
    if not c or "`" in c or "=>" in c or "<" in c or "?" in c.replace("?.", "") or "||" in c or "&&" in c:
        return False
    if re.match(r"(ICO\.|_t\(|tm\()", c):
        return False
    return True


def param_name(code, used):
    c = code.strip()
    while True:  # esc(x), String(x), Number(x), Math.round(x) ... : usa o nome do que está dentro
        m = re.fullmatch(r"(?:esc|String|Number|Math\.round|Math\.floor|Math\.max|Math\.min)\((.*)\)", c)
        if not m:
            break
        c = m.group(1).strip()
    base = "v"
    if re.fullmatch(r"[\w$.?\[\]]+", c):
        mm = re.search(r"([A-Za-z_]\w*)\s*$", re.sub(r"\[.*?\]", "", c))
        if mm:
            base = mm.group(1)
    base = re.sub(r"^_+", "", base) or "v"
    name, k = base, 1
    while name in used:
        k += 1
        name = f"{base}{k}"
    used.add(name)
    return name


def js_str(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


class Lexer:
    def __init__(self, src, report):
        self.s = src
        self.report = report

    def line(self, i):
        return self.s.count("\n", 0, i) + 1

    def code(self, i, stop_brace=False):
        s, out, depth, prev = self.s, [], 0, ""
        while i < len(s):
            c = s[i]
            if s.startswith("//", i):
                j = s.find("\n", i); j = len(s) if j < 0 else j
                out.append(s[i:j]); i = j; continue
            if s.startswith("/*", i):
                j = s.find("*/", i) + 2
                out.append(s[i:j]); i = j; continue
            if c == "/" and self.regex_allowed(prev, out):
                j = self.skip_regex(i)
                out.append(s[i:j]); i = j; prev = "x"; continue
            if c in "\"'":
                j, lit = self.string(i)
                new, j2 = self.decide_literal(i, j, lit, "".join(out))
                out.append(new); i = j2; prev = "x"; continue
            if c == "`":
                j, txt = self.template(i)
                out.append(txt); i = j; prev = "x"; continue
            if stop_brace:
                if c == "{": depth += 1
                elif c == "}":
                    if depth == 0:
                        return i, "".join(out)
                    depth -= 1
            out.append(c)
            if not c.isspace():
                prev = c
            i += 1
        return i, "".join(out)

    def regex_allowed(self, prev, out):
        if prev in ("", "(", ",", "=", ":", "[", "!", "&", "|", "?", "{", "}", ";", "+", "-", "*", "%", "<", ">", "~", "^"):
            return True
        if prev.isalnum() or prev in "_$)]":
            m = re.search(r"([A-Za-z_$][\w$]*)$", "".join(out).rstrip())
            return bool(m and m.group(1) in KEYWORDS_BEFORE_REGEX)
        return False

    def skip_regex(self, i):
        s, j, in_class = self.s, i + 1, False
        while j < len(s):
            if s[j] == "\\": j += 2; continue
            if s[j] == "[": in_class = True
            elif s[j] == "]": in_class = False
            elif s[j] == "/" and not in_class:
                j += 1
                while j < len(s) and s[j].isalpha(): j += 1
                return j
            elif s[j] == "\n": return i + 1
            j += 1
        return j

    def string(self, i):
        s, q, j = self.s, self.s[i], i + 1
        while j < len(s):
            if s[j] == "\\": j += 2; continue
            if s[j] == q: return j + 1, s[i + 1:j]
            j += 1
        return j, s[i + 1:]

    # ---------- "..." e '...' ----------
    def decide_literal(self, i, j, lit, before):
        raw = self.s[i:j]
        if not is_ui_text(lit):
            return raw, j
        pre = before.rstrip()
        post = self.s[j:j + 14].lstrip()
        if post.startswith(":") and (pre.endswith("{") or pre.endswith(",")):
            return raw, j
        if re.search(r"(invoke|listen|querySelector|querySelectorAll|addEventListener|getElementById|\$|\$\$|get|set|getItem|setItem|removeItem|toggle|add|remove|contains|setAttribute|getAttribute|createElement|Event|from|import|require|includes|startsWith|endsWith|test|match|split|join|find|case)\s*\(\s*$", pre):
            return raw, j
        if re.search(r"(===|!==|==|!=|case)\s*$", pre) or post.startswith(("===", "!==")):
            return raw, j
        # "Texto: " + variavel  ->  _t("Texto: {v}", { v: variavel })
        m = re.match(r"\s*\+\s*([A-Za-z_$][\w$.]*)\s*(?=[);,}\]])", self.s[j:])
        if m and not re.search(r"\+\s*$", pre):
            var = m.group(1)
            nm = "e" if var in ERR_NAMES else (re.sub(r"\W", "", var.split(".")[-1]) or "v")
            val = f"tm({var})" if var in ERR_NAMES else var
            return f"_t({js_str(lit + '{' + nm + '}')}, {{ {nm}: {val} }})", j + m.end()
        if re.search(r"\+\s*$", pre) or post.startswith("+"):
            self.report.append({"tipo": "CONCAT", "linha": self.line(i), "texto": lit})
            return raw, j
        if "{" in lit or "\\" in lit:
            self.report.append({"tipo": "ESPECIAL", "linha": self.line(i), "texto": lit})
            return raw, j
        q = raw[0]
        return f"_t({q}{lit}{q})", j

    # ---------- template literals ----------
    def template(self, i):
        s, j = self.s, i + 1
        parts, buf = [], []
        start_line = self.line(i)
        while j < len(s):
            c = s[j]
            if c == "\\":
                buf.append(s[j:j + 2]); j += 2; continue
            if c == "`":
                parts.append(("s", "".join(buf))); j += 1
                break
            if c == "$" and s.startswith("${", j):
                parts.append(("s", "".join(buf))); buf = []
                k, expr = self.code(j + 2, stop_brace=True)
                parts.append(("e", expr)); j = k + 1; continue
            buf.append(c); j += 1
        return j, "`" + self.render(parts, start_line) + "`"

    def tokenize(self, parts):
        """Divide o template em: ('text',s) ('param',code) ('markup',code) ('tag',pieces,nome,fecha)."""
        toks, in_tag, tag, quote = [], False, [], None
        for k, text in parts:
            if k == "e":
                if in_tag:
                    tag.append(("e", text))
                else:
                    toks.append(("param" if simple_expr(text) else "markup", text))
                continue
            p, n = 0, len(text)
            while p < n:
                if in_tag:
                    ch = text[p]
                    if quote:
                        if ch == quote: quote = None
                    elif ch in "\"'":
                        quote = ch
                    elif ch == ">":
                        tag.append(("s", ch)); toks.append(self.close_tag(tag)); tag, in_tag = [], False; p += 1; continue
                    tag.append(("s", ch)); p += 1
                    continue
                lt = text.find("<", p)
                seg_end = n if lt < 0 else lt
                if seg_end > p:
                    toks.append(("text", text[p:seg_end]))
                p = seg_end
                if lt >= 0:
                    in_tag, tag, quote = True, [("s", "<")], None
                    p = lt + 1
        if in_tag:
            toks.append(self.close_tag(tag))
        return toks

    @staticmethod
    def close_tag(pieces):
        raw = "".join(x if k == "s" else "${" + x + "}" for k, x in pieces)
        m = re.match(r"</?\s*([A-Za-z][\w-]*)", raw)
        return ("tag", pieces, m.group(1).lower() if m else "", raw.startswith("</"))

    def tag_text(self, pieces, line):
        """Reescreve a tag trocando title/placeholder/alt/aria-label por _t()."""
        PH, flat = {}, []
        for idx, (k, x) in enumerate(pieces):
            if k == "s":
                flat.append(x)
            else:
                PH[idx] = x
                flat.append(f"\x00{idx}\x00")
        flat = "".join(flat)

        def attr(m):
            val = m.group(2)
            codes = re.findall(r"\x00(\d+)\x00", val)
            plain = re.sub(r"\x00\d+\x00", "{}", val)
            if not is_ui_text(plain.replace("{}", " ")):
                return m.group(0)
            if any(not simple_expr(PH[int(c)]) for c in codes):
                self.report.append({"tipo": "MANUAL", "linha": line, "texto": f'{m.group(1)}="{plain}"'})
                return m.group(0)
            used, params, key = set(), [], val
            for c in codes:
                nm = param_name(PH[int(c)], used)
                key = key.replace(f"\x00{c}\x00", "{" + nm + "}", 1)
                params.append(nm if nm == PH[int(c)].strip() else f"{nm}: {PH[int(c)].strip()}")
            call = f"_t({js_str(key)}" + (", { " + ", ".join(params) + " }" if params else "") + ")"
            return f'{m.group(1)}="${{{call}}}"'

        flat = re.sub(r"(" + "|".join(ATTRS) + r')="([^"]*)"', attr, flat)
        return re.sub(r"\x00(\d+)\x00", lambda m: "${" + PH[int(m.group(1))] + "}", flat)

    def render(self, parts, line):
        toks = self.tokenize(parts)
        out, i, n = [], 0, len(toks)
        while i < n:
            t = toks[i]
            if t[0] == "tag":
                out.append(self.tag_text(t[1], line)); i += 1; continue
            if t[0] == "markup":
                out.append("${" + t[1] + "}"); i += 1; continue
            j, run = i, []
            while j < n:
                u = toks[j]
                if u[0] in ("text", "param") or (u[0] == "tag" and u[2] in INLINE_TAGS):
                    run.append(u); j += 1
                else:
                    break
            out.append(self.emit_run(run, line))
            i = j
        return "".join(out)

    def emit_run(self, run, line):
        def raw_of(u):
            if u[0] == "text": return u[1]
            if u[0] == "param": return "${" + u[1] + "}"
            return "".join(x if k == "s" else "${" + x + "}" for k, x in u[1])
        original = "".join(raw_of(u) for u in run)
        static = "".join(u[1] for u in run if u[0] == "text")
        if not is_ui_text(static):
            return original
        for u in run:
            if u[0] == "tag" and any(k == "e" for k, _ in u[1]):
                self.report.append({"tipo": "MANUAL", "linha": line, "texto": original.strip()[:90]})
                return original
        lead = original[:len(original) - len(original.lstrip())]
        trail = original[len(original.rstrip()):]
        used, params, key = set(), [], []
        for u in run:
            if u[0] == "text":
                key.append(u[1])
            elif u[0] == "param":
                nm = param_name(u[1], used)
                key.append("{" + nm + "}")
                params.append(nm if nm == u[1].strip() else f"{nm}: {u[1].strip()}")
            else:
                key.append("".join(x for k, x in u[1]))
        k = re.sub(r"\s+", " ", "".join(key)).strip()
        call = f"_t({js_str(k)}" + (", { " + ", ".join(params) + " }" if params else "") + ")"
        return f"{lead}${{{call}}}{trail}"


def transform(src):
    report = []
    _, new = Lexer(src, report).code(0)
    return new, report


def selftest():
    cases = [
        ('x.textContent = "Salvo.";', 'x.textContent = _t("Salvo.");'),
        ('setStatus("Erro: " + e);', 'setStatus(_t("Erro: {e}", { e: tm(e) }));'),
        ('a.innerHTML = `<p>Abra <b>${esc(d.url)}</b> e digite o código:</p>`;', 'a.innerHTML = `<p>${_t("Abra <b>{url}</b> e digite o código:", { url: esc(d.url) })}</p>`;'),
        ('a = `<button title="Remover">Remover</button>`;', 'a = `<button title="${_t("Remover")}">${_t("Remover")}</button>`;'),
        ('a = `<div>${ICO.play}Assistir</div>`;', 'a = `<div>${ICO.play}${_t("Assistir")}</div>`;'),
        ('s(`Baixando ${model}…`);', 's(`${_t("Baixando {model}…", { model })}`);'),
        ('a = `<h2>Resultados para “${esc(q)}”</h2>`;', 'a = `<h2>${_t("Resultados para “{q}”", { q: esc(q) })}</h2>`;'),
        ('a = `<span class="ver">v${m.version}</span>`;', 'a = `<span class="ver">v${m.version}</span>`;'),
        ('a = `<button title="Ordenar: ${esc(S[k])}">x</button>`;', 'a = `<button title="${_t("Ordenar: {S}", { S: esc(S[k]) })}">x</button>`;'),
        ('a = `<h3>Elenco</h3>`; k("beforeend", "x");', 'a = `<h3>${_t("Elenco")}</h3>`; k("beforeend", "x");'),
        ('$("#id").hidden = true; invoke("play_stop");', '$("#id").hidden = true; invoke("play_stop");'),
    ]
    bad = 0
    for src, want in cases:
        got, _ = transform(src)
        ok = got == want
        bad += (not ok)
        print(("ok   " if ok else "ERRO ") + src[:72])
        if not ok:
            print("   esperado:", want, "\n   obtido:  ", got)
    print(f"\n{len(cases) - bad}/{len(cases)} casos ok")
    sys.exit(1 if bad else 0)


def main():
    if "--selftest" in sys.argv:
        selftest()
    path = sys.argv[1]
    src = open(path, encoding="utf-8").read()
    new, report = transform(src)
    if "--apply" in sys.argv:
        open(path, "w", encoding="utf-8").write(new)
    json.dump(report, open("/tmp/claude-1000/i18n-report.json", "w"), ensure_ascii=False, indent=1)
    by = {}
    for r in report:
        by.setdefault(r["tipo"], []).append(r)
    print(f"{path}: {new.count('_t(') - src.count('_t(')} chamadas _t() novas | pendências: " + (", ".join(f"{k}={len(v)}" for k, v in by.items()) or "nenhuma"))


if __name__ == "__main__":
    main()
