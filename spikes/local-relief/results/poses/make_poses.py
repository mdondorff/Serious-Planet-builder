# SPIKE-166: writes the sheet's pose files, one a place (capture-stills format, TEST-048): eye 1.8 m, 30 m and 300 m above the ground,
# the sun 20 degrees up in the afternoon (declination 20), hour solved per place: cos H = (sin e - sin lat sin dec) / (cos lat cos dec).
# Places: the owner's frames f47911 and f35510 (alpine) and the probe's spots (`relief_probe --task spots`) for hills, piedmont and coast.
import math, sys, os

PLACES = {
    # name: (lat, lon, heading)
    "alpine-f47911": (-38.072516624, -161.378062363, 122.3085),
    "alpine-f35510": (-38.259779, -161.631079, 106.65),
    "hills": (22.578622, -25.296075, 200.0),
    "piedmont": (18.625197, -0.433236, 200.0),
    "coast": None,
}

def hour(lat, e=20.0, dec=20.0):
    r = math.radians
    c = (math.sin(r(e)) - math.sin(r(lat)) * math.sin(r(dec))) / (math.cos(r(lat)) * math.cos(r(dec)))
    return 12.0 + math.degrees(math.acos(max(-1.0, min(1.0, c)))) / 15.0

def write(out, name, lat, lon, heading):
    h = hour(lat)
    poses = [("eye", 1.8, 0.0, 4.0), ("m30", 30.0, 150.0, 15.0), ("m300", 300.0, 900.0, 20.0)]
    with open(os.path.join(out, f"poses-{name}.toml"), "w") as f:
        f.write(f"# SPIKE-166 sheet poses: {name} (make_poses.py); sun 20 deg up, declination 20, local hour {h:.3f}\n\n")
        f.write(f"[place]\nlat = {lat}\nlon = {lon}\n")
        for (pn, alt, back, pitch) in poses:
            f.write(f"\n[[pose]]\nname = \"{name}-{pn}\"\naltitude_m = {alt}\nback_m = {back}\nheading_deg = {heading}\npitch_deg = {pitch}\n"
                    f"sun_local_hours = {h:.3f}\nsun_declination_deg = 20.0\n")

if __name__ == "__main__":
    out = sys.argv[1]
    if len(sys.argv) > 2:
        lat, lon = float(sys.argv[2]), float(sys.argv[3])
        PLACES["coast"] = (lat, lon, 200.0)
    for name, p in PLACES.items():
        if p:
            write(out, name, *p)
