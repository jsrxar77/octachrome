"""The site in another language: guide/<language>.json gives each piece of English text its translation.

English is the only source. build-site.py builds each page in English and passes it through here. A piece is what a reader takes as one:
a paragraph, a cell, a heading, with its own <b>, <code> or links inside. A piece with no translation stays in English and is
reported, and check-site.py refuses the site until guide/<language>.json has it.
"""
import json, pathlib, re

INLINE = {"a", "b", "i", "em", "strong", "code", "kbd", "span", "br", "sub", "sup", "u"}
TOKEN = re.compile(r"(<!--.*?-->|<script\b.*?</script>|<style\b.*?</style>|<svg\b.*?</svg>|<[^>]+>)", re.S)
ATTRIBUTE = re.compile(r'\b(alt|aria-label|placeholder|title|content)="([^"]*)"')
LETTERS = re.compile(r"[A-Za-z]{2}")


class Translation:
    def __init__(self, path):
        table = json.loads(pathlib.Path(path).read_text())
        self.text, self.code, self.missing, self.used = table["text"], table["code"], [], set()

    def say(self, english):
        """The translation of a piece of text (its spaces and line ends do not matter)."""
        key = " ".join(english.split())
        if not LETTERS.search(re.sub(r"<[^>]+>|&\w+;", "", key)):
            return english
        number = re.search(r"\d+", key)
        if key not in self.text and number:  # a count that changes: {n} in the table
            counted = key.replace(number[0], "{n}", 1)
            if counted in self.text:
                self.used.add(counted)
                return self.text[counted].replace("{n}", number[0])
        self.used.add(key)
        if key not in self.text:
            if key not in self.missing:
                self.missing.append(key)
            return english
        return self.text[key] or english  # empty: the same in both languages

    def problems(self):
        """What check-site.py refuses: text with no translation, and translations of text that is no longer there."""
        return {"missing": self.missing, "unused": [k for k in (*self.text, *self.code) if k not in self.used]}

    def script(self, js):
        """The words a script writes on the page: exact pieces of code, each with its translation."""
        for english, other in self.code.items():
            if english in js:
                self.used.add(english)
                js = js.replace(english, other)
        return js

    def page(self, html):
        out, run = [], []

        def flush():
            piece = "".join(run)
            run.clear()
            body = piece.strip()
            if body:
                at = piece.index(body)
                # a tag that opens or closes alone at an end belongs to the page, not to the text
                out.append(piece[:at] + self.trimmed(body) + piece[at + len(body):])
            else:
                out.append(piece)

        for token in TOKEN.split(html):
            name = re.match(r"</?([a-zA-Z0-9]+)", token)
            if not token.startswith("<") or (name and name[1].lower() in INLINE) or token.startswith("<svg"):
                run.append(token)
                continue
            flush()
            if token.startswith("<script"):
                out.append(self.script(token))
            elif token.startswith(("<style", "<!--")) or "property=" in token or "twitter:" in token:
                out.append(token)
            elif name and name[1].lower() == "meta" and 'name="description"' not in token:
                out.append(token)
            else:
                out.append(ATTRIBUTE.sub(lambda m: f'{m[1]}="{self.say(m[2])}"', token))
        flush()
        return "".join(out)

    def trimmed(self, body):
        """One piece; several links in a row with nothing between them are one piece each."""
        links = re.findall(r"<a\b[^>]*>.*?</a>", body, re.S)
        if len(links) > 1 and not LETTERS.search(re.sub(r"<a\b[^>]*>.*?</a>", "", body, flags=re.S)):
            return re.sub(r"(<a\b[^>]*>)(.*?)(</a>)", lambda m: m[1] + self.say(m[2]) + m[3], body, flags=re.S)
        loose = re.search(r"</(\w+)>$", body)
        if loose and len(re.findall(rf"<{loose[1]}\b", body)) < body.count(loose[0]):
            return self.trimmed(body[: -len(loose[0])]) + loose[0]
        whole = re.fullmatch(r"(<(\w+)\b[^>]*>)((?:(?!<\2\b).)*)(</\2>)", body, re.S)
        if whole and whole[2] in INLINE:
            return whole[1] + self.trimmed(whole[3]) + whole[4]
        lead = re.match(r"\s*(?:<svg\b.*?</svg>\s*)+", body, re.S)
        if lead:
            return lead[0] + self.trimmed(body[lead.end():]) if body[lead.end():] else body
        return self.say(body)
