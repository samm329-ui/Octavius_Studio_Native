"""Render the map as a self-contained HTML file with SVG diagrams.

Requires the Python markdown package. Diagram input is the small flowchart
subset used in README.md, with explicit node declarations and --> edges.
"""
from pathlib import Path
from html import escape
from collections import defaultdict, deque
import re
import textwrap
import markdown

HERE = Path(__file__).resolve().parent

def diagram(source, index):
    nodes = dict(re.findall(r'^\s*(\w+)\["([^"]+)"\]\s*$', source, re.M))
    edges = re.findall(r'^\s*(\w+)\s*-->\s*(\w+)\s*$', source, re.M)
    if not nodes or any(a not in nodes or b not in nodes for a, b in edges):
        raise ValueError(f'Invalid diagram {index}')
    # DFS marks feedback links so that the remaining graph can be layered.
    adjacency = defaultdict(list)
    for a, b in edges:
        adjacency[a].append(b)
    color = {}
    feedback = set()
    def visit(a):
        color[a] = 1
        for b in adjacency[a]:
            if color.get(b) == 1:
                feedback.add((a, b))
            elif not color.get(b):
                visit(b)
        color[a] = 2
    for a in nodes:
        if not color.get(a):
            visit(a)
    forward = [(a, b) for a, b in edges if (a, b) not in feedback]
    indegree = dict.fromkeys(nodes, 0)
    children = defaultdict(list)
    for a, b in forward:
        indegree[b] += 1
        children[a].append(b)
    queue = deque(a for a in nodes if indegree[a] == 0)
    rank = dict.fromkeys(nodes, 0)
    while queue:
        a = queue.popleft()
        for b in children[a]:
            rank[b] = max(rank[b], rank[a] + 1)
            indegree[b] -= 1
            if not indegree[b]:
                queue.append(b)
    rows = defaultdict(list)
    for a in nodes:
        rows[rank[a]].append(a)
    box_w, box_h, gap_x, gap_y, margin = 206, 60, 30, 48, 30
    max_cols = max(map(len, rows.values()))
    width = max_cols * (box_w + gap_x) - gap_x + 2 * margin + 36
    height = (max(rows) + 1) * (box_h + gap_y) - gap_y + 2 * margin
    pos = {}
    for row, items in rows.items():
        left = (width - 36 - (len(items) * (box_w + gap_x) - gap_x)) / 2
        for col, a in enumerate(items):
            pos[a] = (left + col * (box_w + gap_x), margin + row * (box_h + gap_y))
    parts = [f'<svg role="img" aria-label="Subsystem flow diagram {index}" viewBox="0 0 {width} {height}" xmlns="http://www.w3.org/2000/svg">',
             f'<defs><marker id="arr{index}" markerWidth="8" markerHeight="8" refX="7" refY="4" orient="auto"><path d="M0 0 L8 4 L0 8 Z" fill="#69839d"/></marker></defs>']
    for a, b in edges:
        x, y = pos[a]
        u, v = pos[b]
        if (a, b) in feedback:
            # Feedback runs outside the nodes along the right margin.
            x1, y1, x2, y2 = x + box_w, y + box_h/2, u + box_w, v + box_h/2
            lane = width - 8
            d = f'M{x1} {y1} H{lane} V{y2} H{x2}'
            dash = ' stroke-dasharray="5 4"'
        elif rank[b] - rank[a] > 1:
            x1, y1, x2, y2 = x + box_w, y + box_h/2, u + box_w, v + box_h/2
            lane = width - 18
            d = f'M{x1} {y1} H{lane} V{y2} H{x2}'
            dash = ''
        else:
            x1, y1, x2, y2 = x + box_w/2, y + box_h, u + box_w/2, v
            mid = (y1+y2)/2
            d = f'M{x1} {y1} C{x1} {mid} {x2} {mid} {x2} {y2}'
            dash = ''
        parts.append(f'<path d="{d}" fill="none" stroke="#69839d" stroke-width="1.6"{dash} marker-end="url(#arr{index})"/>')
    for a, label in nodes.items():
        x, y = pos[a]
        lines = textwrap.wrap(label, width=27)
        parts.append(f'<rect x="{x}" y="{y}" width="{box_w}" height="{box_h}" rx="9" fill="#eef5fa" stroke="#9ab2c8"/>')
        for i, line in enumerate(lines):
            ty = y + box_h/2 + (i - (len(lines)-1)/2)*16 + 5
            parts.append(f'<text x="{x+box_w/2}" y="{ty}" text-anchor="middle" fill="#17324a" font-size="13" font-family="Segoe UI, sans-serif">{escape(line)}</text>')
    return '<div class="diagram">' + ''.join(parts) + '</svg></div>'

source = (HERE / 'README.md').read_text(encoding='utf-8')
counter = [0]
def substitute(m):
    counter[0] += 1
    return '\n\n' + diagram(m[1], counter[0]) + '\n\n'
source = re.sub(r'```mermaid\s*\n(.*?)\n```', substitute, source, flags=re.S)
body = markdown.markdown(source, extensions=['tables', 'fenced_code', 'toc'])
headings = re.findall(r'<h2 id="([^"]+)">(.*?)</h2>', body)
nav = ''.join(f'<a href="#{slug}">{title}</a>' for slug, title in headings)
html = f"""<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Octavius Studio connection map</title>
<style>
*{{box-sizing:border-box}}body{{margin:0;background:#f5f7fa;color:#213547;font:16px/1.55 'Segoe UI',system-ui,sans-serif}}
aside{{position:fixed;inset:0 auto 0 0;width:265px;background:#172d40;color:#fff;overflow:auto;padding:22px 16px}}
aside strong{{display:block;font-size:20px;margin-bottom:12px}}aside a{{display:block;color:#dbe8f4;text-decoration:none;padding:6px 8px;border-radius:5px;font-size:14px}}aside a:hover{{background:#29455d}}
input{{width:100%;padding:9px;border:1px solid #8098ac;border-radius:6px;margin-bottom:12px}}main{{margin-left:265px;max-width:1450px;padding:30px 42px 80px}}h1{{font-size:34px}}h2{{border-top:2px solid #d4e0ea;margin-top:38px;padding-top:20px;scroll-margin-top:12px}}a{{color:#185b95}}.diagram{{overflow:auto;background:white;border:1px solid #d4e0ea;border-radius:12px;padding:10px;margin:16px 0}}svg{{display:block;min-width:430px;max-height:none;width:100%}}table{{border-collapse:collapse;width:100%;background:white}}td,th{{padding:8px;border:1px solid #d4e0ea;text-align:left}}code{{background:#e3eaf0;padding:2px 4px;border-radius:3px}}@media(max-width:850px){{aside{{position:static;width:auto;max-height:260px}}main{{margin:0;padding:16px}}}}
</style></head><body><aside><strong>Connection map</strong><input id="filter" placeholder="Filter sections" aria-label="Filter navigation">{nav}</aside><main>{body}</main>
<script>document.getElementById('filter').addEventListener('input',e=>{{let q=e.target.value.toLowerCase();document.querySelectorAll('aside a').forEach(a=>a.hidden=!a.textContent.toLowerCase().includes(q))}})</script>
</body></html>"""
# The Markdown link to the visual view is redundant inside the visual view.
html = html.replace('<a href="map.html">map.html</a>', 'this visual view')
(HERE / 'map.html').write_text(html, encoding='utf-8')
print(f'Wrote map.html with {counter[0]} SVG diagrams')
