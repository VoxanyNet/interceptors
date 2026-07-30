#version 100
precision lowp float;


varying vec2 uv;
uniform sampler2D Texture;
uniform sampler2D Mask;
uniform float rotation;

void main() {
    
    vec4 normal_raw = texture2D(Texture, uv);
    vec3 normal = normal_raw.rgb;
    
    if (normal_raw.a == 0.) {
        discard;
        return;
    }
    // only sample mask after we checked the normal alpha to save some time i hope
    
    vec4 mask = texture2D(Mask, uv);
    // if (mask.r < 0.5 || normal_raw.a < 0.1 ) {
    //     discard;
    //     return
    // }
    if (mask.r < 0.5 ) {
        discard;
        return;
    }


    normal = normal * 2.0 - 1.0;

    float c = cos(rotation);
    float s = sin(rotation);

    mat2 rot = mat2(
        c, -s,
        s, c
    );

    normal.xy = rot * normal.xy;

    normal = normalize(normal);

    normal = normal * 0.5 + 0.5;

    gl_FragColor = vec4(normal, 1.0);
}