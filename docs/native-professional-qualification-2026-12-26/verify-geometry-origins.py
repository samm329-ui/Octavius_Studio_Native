"""Check floating-point AABB origins for the 90-degree geometry fixture."""
import math

angle = math.pi / 2
c, s = math.cos(angle), math.sin(angle)
corners = [(0, 0), (320, 0), (0, 180), (320, 180)]
xs = [(x-160)*c - (y-90)*s for x, y in corners]
ys = [(x-160)*s + (y-90)*c for x, y in corners]
origin = (160+min(xs), 90+min(ys))
print("rotation_aabb_origin", repr(origin), "integer_truncation", tuple(map(int, origin)))
print("continuous_reference", (70, -70))
