#!/usr/bin/env python3
"""Project the supplied Scene PH extraction onto the HUD and MP4 renderer inputs."""
import argparse
import hashlib
import json
import shutil
import zlib
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("scene_data", type=Path)
parser.add_argument("animation_clips", type=Path)
args = parser.parse_args()
target = Path(__file__).resolve().parents[1] / "assets/video/scenes"
target.mkdir(parents=True, exist_ok=True)
sources = {}

def read(path):
    raw = path.read_bytes()
    sources[path.name] = hashlib.sha256(raw).hexdigest()
    return json.loads(raw)

bindings = read(args.scene_data / "animation-bindings.json")
transform_fields = {
    "m_Father", "m_GameObject", "m_AnchorMin", "m_AnchorMax",
    "m_AnchoredPosition", "m_SizeDelta", "m_Pivot", "m_LocalRotation",
    "m_LocalScale", "m_LocalPosition",
}
clip_fields = (
    "m_Name", "m_MuscleClip", "m_ClipBindingConstant", "m_FloatCurves",
    "m_PPtrCurves", "m_RotationCurves", "m_CompressedRotationCurves",
    "m_PositionCurves", "m_EulerCurves", "m_ScaleCurves", "m_Events",
)

def extract_animations(filename, scene_file, clips):
    animations = []
    for animator_id, name in clips:
        animator = next(
            row for row in bindings if row["scene_data"] == filename
            and row["game_object"]["file"] == scene_file
            and row["game_object"]["id"] == animator_id
        )
        metadata = next(c for c in animator["clips"] if c["name"] == name)
        if name == "Loading":
            for binding in metadata["bindings"]:
                if (binding["object_paths"] == ["Canvas/Image"]
                        and binding["attribute"] == zlib.crc32(b"m_FillOrigin")):
                    binding["property"] = "m_FillOrigin"
        path = args.animation_clips / f'{name}--{metadata["file"]}--{metadata["id"]}.json'
        raw = read(path)
        # Keep the original curve representation and the decoder's validation fields.
        clip = {k: raw[k] for k in clip_fields if k in raw}
        identity = {k: animator["game_object"][k] for k in ("id", "file")}
        animations.append({"animator": identity, "metadata": metadata, "clip": clip})
    return animations


for key, filename, scene_file, clips in (
    ("opening", "SongSelector-StartInfos.json", "level7",
     ((34, "LevelStart"), (24, "StartInfoFadeOut"), (153, "Loading"))),
    ("results", "LevelOver.json", "level13", ((40, "LevelOvarAnimation"),)),
):
    records, styles = [], {}
    for original in read(args.scene_data / filename):
        if original["file"] != scene_file:
            continue
        kind = original["type"]
        record = {k: original[k] for k in ("file", "id", "type", "name")}
        fields = original["data"] or {}
        if kind == "GameObject":
            record["data"] = {"m_IsActive": fields.get("m_IsActive", True)}
        elif kind in ("RectTransform", "Transform"):
            record["data"] = {k: v for k, v in fields.items() if k in transform_fields}
            record["references"] = [
                r for r in original.get("references", [])
                if r["field"].startswith("m_Children[") or r["field"] in transform_fields
            ]
        elif kind == "Canvas":
            record["data"] = {k: fields[k] for k in ("m_GameObject", "m_RenderMode")}
        elif original.get("game_object") and original.get("ui_fields"):
            graphic = original["ui_fields"]
            object_id = str(original["game_object"]["id"])
            if graphic.get("polygon_points"):
                record["game_object"] = original["game_object"]
                record["ui_fields"] = {"polygon_points": graphic["polygon_points"]}
                record["data"] = {"m_Enabled": fields.get("m_Enabled", 1)}
            else:
                record = None
            if graphic.get("color"):
                style = {k: graphic[k] for k in ("color", "font_size", "alignment") if k in graphic}
                if "font_size" in style:
                    style["font_id"] = graphic["font"]["m_PathID"]
                    if graphic.get("best_fit"):
                        style["best_fit_min_size"] = graphic["min_size"]
                if object_id not in styles or "font_size" in style or graphic.get("polygon_points"):
                    styles[object_id] = style
        else:
            record = None
        if record:
            records.append(record)

    animations = extract_animations(filename, scene_file, clips)
    (target / f"{key}.json").write_text(json.dumps({
        "records": records, "styles": styles, "animations": animations,
    }, ensure_ascii=False, separators=(",", ":")) + "\n", encoding="utf-8")

level = {row["id"]: row for row in read(args.scene_data / "Level.json") if row["file"] == "level12"}
hud = extract_animations("Level.json", "level12", ((3, "LevelStart"), (3, "LevelOver")))
(target / "hud.json").write_text(json.dumps({
    "animations": hud,
}, ensure_ascii=False, separators=(",", ":")) + "\n", encoding="utf-8")

def xy(vector):
    return [vector["x"], vector["y"]]


def hud_slot(transform, graphic, edge_offset=None):
    rect = level[transform]["data"]
    style = level[graphic]["ui_fields"]
    position = xy(rect["m_AnchoredPosition"])
    if edge_offset is not None:
        position[0] = edge_offset
    result = {
        "position": position,
        "size": xy(rect["m_SizeDelta"]),
        "pivot": xy(rect["m_Pivot"]),
        "color": style["color"],
    }
    if "font_size" in style:
        assert style["font"]["m_PathID"] == 50
        result.update(font_size=style["font_size"], alignment=style["alignment"])
        if style["best_fit"]:
            result["min_size"] = style["min_size"]
    return result


hud_target = target.parent / "hud"
hud_target.mkdir(exist_ok=True)
# LevelUICont.Update positions the four corner objects relative to the edge of
# the central 16:9 playfield. ProgressControl.Update translates the right pivot.
# The world canvas uses scale .01 and the gameplay camera's orthographic size is 5.
layout = {
    "canvas_height": 1000.0,
    "max_aspect": 16 / 9,
    "pause": hud_slot(152, 217, 50.58879852294922),
    "score": hud_slot(121, 164, -237.3887939453125),
    "combo": hud_slot(127, 173),
    "combo_text": hud_slot(140, 192),
    "progress": hud_slot(137, 187),
    # SongsName's rect starts at the lower-left of the identical SongNameCanvas.
    "name": hud_slot(148, 181, 40.0),
    "level": hud_slot(128, 175, -40.0),
}
(hud_target / "layout.json").write_text(json.dumps(layout, indent=2) + "\n", encoding="utf-8")
hud_files = {"layout.json": "data/Level.json"}
for name, original in (
    ("pause.png", "Pause--sharedassets12.assets--67.png"),
    ("progress.png", "Prograss bar打歌界面与暂停 素材_0--sharedassets12.assets--64.png"),
):
    shutil.copyfile(args.animation_clips.parent / "Sprite" / original, hud_target / name)
    hud_files[name] = f"assets/Sprite/{original}"
(hud_target / "SOURCE.json").write_text(json.dumps({
    "source": "User-supplied Scene PH extraction from Phigros 4.1.0, Android build 161",
    "author": "PigeonGames",
    "layout_source_sha256": sources["Level.json"],
    "layout_behavior": ["LevelUICont.Update", "ProgressControl.Update", "ScoreControl.Update"],
    "files": {
        name: {
            "source_file": original,
            "sha256": hashlib.sha256((hud_target / name).read_bytes()).hexdigest(),
            "bytes": (hud_target / name).stat().st_size,
        }
        for name, original in hud_files.items()
    },
}, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

(target / "SOURCE.json").write_text(json.dumps({
    "source": "User-supplied Scene PH extraction from Phigros 4.1.0, Android build 161",
    "layout_solver": "BigCamper68/Scene-ph-rust@b13d44db16c43a46d16adc0614cc393c406fc4ab",
    "input_sha256": sources,
}, indent=2) + "\n", encoding="utf-8")
