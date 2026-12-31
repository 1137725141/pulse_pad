#!/usr/bin/env python3
"""Check literal translation calls and UI bindings against the bundled catalogs."""
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
CODES = ("en", "zh-CN", "zh-TW", "ja", "ko", "es", "fr", "pt-BR")
LITERAL = re.compile(r'"((?:\\.|[^"\\\n])*)"')
CALL = re.compile(r"\b(I18n\.(?:t|f|two|count|caption)|msg!|tr|plural)\s*\(")
LEXEMES = re.compile(r'"(?:\\.|[^"\\])*"|[()[\]{},]')
BINDING = re.compile(
    r"\b(?:text|title|label|description|placeholder-text|accessible-label|accessible-description)"
    r"\s*:\s*([^;]+)"
)
TEXT_FIELDS = re.compile(r"\bText(?:Input|Edit)?\s*\{([^{}]*)")
# Literal technical labels and units, plus model values used in conditions.
FIXED = {
    "PulsePad", "PulsePad · Noto Sans CJK SC · OFL 1.1", "GPL-3.0-only",
    "CPU", "GPU", "MEM", "VPS", "PID", "NVIDIA", "GiB", "°C", "#RRGGBB",
    "m", "s", "s  ·", "5m", "·  24h", "/ ms     24h  ›",
    "cpu", "memory", "network", "storage", "gpu", "direct", "peer",
    "task", "today", "rounds", "time",
}


def parameters(text):
    return sorted(re.findall(r"\{(\w+)\}", text))


def load(code):
    table = {}
    for line in (ROOT / "locales" / (code + ".tsv")).read_text().splitlines():
        key, value = line.split("\t")
        if key in table or not value.strip() or "\0" in value:
            raise ValueError(f"{code}: duplicate or empty {key}")
        table[key] = value
    return table


def arguments(source, start):
    """Split top-level arguments while skipping quoted text and nested expressions."""
    depth = 0
    args = []
    previous = start
    for token in LEXEMES.finditer(source, start):
        c = token[0]
        if c.startswith('"'):
            continue
        if depth == 0 and c in ",)":
            args.append(source[previous:token.start()].strip())
            previous = token.end()
            if c == ")":
                return [value for value in args if value]
        elif c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
    raise ValueError("Unterminated translation call")


def check_calls(path, source, english):
    for match in CALL.finditer(source):
        method = match[1]
        args = arguments(source, match.end())
        keys = LITERAL.findall(args[0])
        if method in {"plural", "I18n.count"}:
            keys = [key + suffix for key in keys for suffix in (".one", ".other")]
            names = ["count"]
        elif method == "msg!":
            names = [arg.partition("=")[0].strip() for arg in args[1:]]
        elif method in {"I18n.f", "I18n.caption"}:
            names = ["value"]
        elif method == "I18n.two":
            names = [args[1].strip('"'), args[3].strip('"')]
        else:
            names = []
        for key in keys:
            if not key or key == "service.{name}":
                continue
            if key not in english or parameters(english[key]) != sorted(names):
                raise ValueError(f"{path.name}: check {method} and arguments for {key}")


def check_bindings(path, source, english):
    # Bare Text elements do not inherit Hint's or Action's run-aware face.
    # Check their translated content, not an independent accessibility label.
    for element in TEXT_FIELDS.finditer(source):
        fields = element[1]
        if (re.search(r"(?<![-\w])(?:text|placeholder-text)\s*:[^;]*\bI18n\.", fields)
                and not re.search(r"\bfont-family\s*:\s*Theme\.(label|value)-font\(", fields)):
            line = source.count("\n", 0, element.start()) + 1
            raise ValueError(f"{path.name}:{line}: use a font covering the translated text")
    for binding in BINDING.finditer(source):
        for value in LITERAL.findall(binding[1]):
            if (value.strip() in FIXED or value in english or value + ".one" in english
                    or not any(c.isalpha() for c in value.replace(r"\n", ""))):
                continue
            line = source.count("\n", 0, binding.start()) + 1
            raise ValueError(f"{path.name}:{line}: review hard-coded display text")


def main():
    english = load("en")
    if {f.stem for f in (ROOT / "locales").glob("*.tsv")} != set(CODES):
        raise ValueError("Check the list of supported languages")
    for code in CODES:
        catalog = load(code)
        if catalog.keys() != english.keys():
            raise ValueError(f"{code}: missing or extra translation keys")
        for key, text in catalog.items():
            if parameters(text) != parameters(english[key]):
                raise ValueError(f"{code}: check parameters in {key}")

    used = set()
    for path in [*sorted((ROOT / "ui").rglob("*.slint")), *sorted((ROOT / "src").rglob("*.rs"))]:
        if path.name == "interaction_tests.rs":
            continue
        source = path.read_text()
        # Only skip the test module itself. Production items can follow it,
        # including platform-specific commands built on other CI runners.
        source = re.sub(r"^#\[cfg\(test\)\]\nmod tests \{.*?^\}", "", source, flags=re.M | re.S)
        source = re.sub(r"(?m)^\s*//.*$", "", source)
        used.update(LITERAL.findall(source))
        check_calls(path, source, english)
        if path.suffix == ".slint":
            check_bindings(path, source, english)
        elif re.search(r'\b(?:set_\w*(?:status|message|feedback|hint)|notify|feedback)'
                       r'\(\s*(?:\w+,\s*)?"[^"\n]*[A-Za-z\u3000-\ud7ff]', source):
            raise ValueError(f"{path.name}: review hard-coded Rust display text")

    setup = (ROOT / "src/remote/setup.sh").read_text()
    block = setup.split("done <<'PULSEPAD_MESSAGES'\n", 1)[1].split("PULSEPAD_MESSAGES\n", 1)[0]
    service = {"service." + key: value for key, value in
               (line.split("\t") for line in block.splitlines())}
    if service != {k: v for k, v in english.items() if k.startswith("service.")}:
        raise ValueError("Keep the English installer messages in sync")
    used.update(service)
    for key in english:
        if re.sub(r"\.(one|other)$", "", key) not in used:
            raise ValueError(f"Unreferenced key {key}")
    print(f"Checked {len(CODES)} catalogs × {len(english)} keys, call arguments and UI bindings.")


if __name__ == "__main__":
    try:
        main()
    except ValueError as error:
        raise SystemExit(str(error)) from None
