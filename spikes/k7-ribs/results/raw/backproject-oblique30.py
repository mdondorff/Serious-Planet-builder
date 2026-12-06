"""Item 4 of the E1 look-review: where on the ground is the straight line of hills-low2? Back-project sheet pixels (main panel, 853 x 480, vfov 60) to the sphere and read the face-0 cell coordinates."""
import numpy as np
R = 6371000.0
N = 98304            # L cells per face edge
lat0, lon0 = np.radians(24.6465), np.radians(-23.2759)
def ll(lat, lon): return np.array([np.cos(lat)*np.cos(lon), np.cos(lat)*np.sin(lon), np.sin(lat)])
P = ll(lat0, lon0)
east = np.array([-np.sin(lon0), np.cos(lon0), 0.0])
north = np.array([-np.sin(lat0)*np.cos(lon0), -np.sin(lat0)*np.sin(lon0), np.cos(lat0)])
up = P
hd = np.radians(45.0); pitch = np.radians(30.0)
fwd_h = np.sin(hd)*east + np.cos(hd)*north
# camera: 4 km behind the place, 2 km up (flat offset, then onto the sphere radius R + 2000)
cam = (R*P - 51962.0*fwd_h + 30000.0*up)
cam_up = cam/np.linalg.norm(cam)
f_h = fwd_h - fwd_h.dot(cam_up)*cam_up; f_h /= np.linalg.norm(f_h)
fwd = np.cos(pitch)*f_h - np.sin(pitch)*cam_up
right = np.cross(fwd, cam_up); right /= np.linalg.norm(right)
camu = np.cross(right, fwd)
Wp, Hp = 853.0, 480.0
f = (Hp/2)/np.tan(np.radians(30.0))
def ground(px, py):
    d = fwd + ((px - Wp/2)/f)*right - ((py - Hp/2)/f)*camu
    d /= np.linalg.norm(d)
    # ray-sphere intersection |cam + t d| = R
    b = cam.dot(d); c = cam.dot(cam) - R*R
    disc = b*b - c
    if disc < 0: return None
    t = -b - np.sqrt(disc)
    q = cam + t*d
    return q/np.linalg.norm(q), t
def face0(q):
    u = q[1]/q[0]; v = q[2]/q[0]
    s = np.arctan(u)/(np.pi/4); t = np.arctan(v)/(np.pi/4)
    return (s+1)/2*N, (t+1)/2*N
print("place at cell", face0(P))
print("horizon y expected:", Hp/2 - f*np.tan(np.radians(20) - np.radians(1.44)))
import sys
pts = [(250,125),(375,145),(500,164),(650,181),(853,201)]
if len(sys.argv) > 1:
    pts = [tuple(float(x) for x in a.split(",")) for a in sys.argv[1:]]
for px, py in pts:
    g = ground(px, py)
    if g is None: print(px, py, "sky"); continue
    q, t = g
    x, y = face0(q)
    lat, lon = np.degrees(np.arctan2(q[2], np.hypot(q[0], q[1]))), np.degrees(np.arctan2(q[1], q[0]))
    print(f"px ({px:.0f},{py:.0f}): range {t/1000:.1f} km, lat {lat:.3f} lon {lon:.3f}, cell ({x:.0f}, {y:.0f}), tile ({x/768:.2f}, {y/768:.2f})")
