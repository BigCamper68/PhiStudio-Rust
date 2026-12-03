#version 100
precision mediump float;
varying highp vec2 uv;
uniform sampler2D Active;
uniform sampler2D ActiveSubtract;
uniform sampler2D Ready;
uniform sampler2D ReadySubtract;
uniform sampler2D Disabled;
uniform sampler2D DisabledSubtract;
uniform float Inversion;

float nativeSubtract(float mask) {
    return step(0.09, mask) - step(0.12, mask);
}

vec2 resolve(vec2 mask) {
    if (Inversion > 0.5) {
        return mask.rr;
    }
    float fade = 1.0 - smoothstep(0.1, 0.2, mask.g);
    float strength = nativeSubtract(mask.r) + fade;
    return clamp(vec2(strength, mask.g * strength * 10.0), 0.0, 1.0);
}

void main() {
    float subtract = texture2D(ActiveSubtract, uv).r;
    float active = abs(texture2D(Active, uv).r - (Inversion > 0.5 ? subtract : nativeSubtract(subtract)));
    vec2 disabledSubtract = resolve(texture2D(DisabledSubtract, uv).rg);
    float disabled = texture2D(Disabled, uv).r;
    vec2 readySubtract = resolve(texture2D(ReadySubtract, uv).rg);
    float ready = abs(texture2D(Ready, uv).r - readySubtract.r * readySubtract.g);
    gl_FragColor = vec4(active, ready * abs(disabled - disabledSubtract.g), abs(disabled - disabledSubtract.r * disabledSubtract.g), 1.0);
}
