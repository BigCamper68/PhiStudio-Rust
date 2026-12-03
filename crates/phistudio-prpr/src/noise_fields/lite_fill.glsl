#version 100
precision highp float;
varying vec2 uv;
uniform sampler2D Mask;
uniform sampler2D Palette;
uniform sampler2D Texture;
// Mask texel size, playback seconds, and whether a palette is present.
uniform vec4 FieldParams;

vec3 fieldColor(float layer) {
    if (FieldParams.w < 0.5) {
        return vec3(1.0, 84.0 / 255.0, 84.0 / 255.0);
    }
    return texture2D(Palette, vec2(uv.x, (uv.y + layer) * 0.5)).rgb;
}

void main() {
    vec3 fields = texture2D(Mask, uv).rgb;
    float coverage = max(fields.r, fields.b);
    if (max(coverage, fields.g) < 0.0001) {
        discard;
    }
    vec2 dx = vec2(FieldParams.x, 0.0);
    vec2 dy = vec2(0.0, FieldParams.y);
    float inner = min(min(texture2D(Mask, uv - dx).r, texture2D(Mask, uv + dx).r),
                      min(texture2D(Mask, uv - dy).r, texture2D(Mask, uv + dy).r));
    float edge = max(fields.r - inner, 0.0);
    float grain = texture2D(Texture, uv * vec2(3.0, 2.0) + vec2(0.0, FieldParams.z * 0.2)).r;
    vec3 active = fieldColor(0.0) * (fields.r * (0.32 + grain * 0.16) + edge * 0.43);
    float flash = 0.35 + (0.5 + 0.5 * sin(FieldParams.z * 19.0)) * 0.35;
    vec3 disabled = fieldColor(1.0) * (fields.b * 0.16 + fields.g * flash);
    gl_FragColor = vec4(active + disabled * (1.0 - fields.r), max(fields.r * 0.57, fields.b * 0.15));
}
