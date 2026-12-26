#version 440
// Les 27 lignes du bruit : ce qui arrive de dehors à gauche, ce que le casque laisse passer à droite.
layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;
layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float passe;    // part du bruit qui entre
    float onde;     // avance des vagues
    float bruit;    // 1 : page « Bruit », 0 : ailleurs
    float plat;     // 1 : toutes les lignes réunies en celle de l'égaliseur
    float gauche;   // abscisse du bord gauche
    float haut;     // ordonnée du bord haut
    float pixel;    // taille d'un pixel de l'écran
    vec2 taille;
    vec4 encre;
};

const float PAS = 8.2, YC = 292.0, ZERO = 262.0, L = 984.0;

float ligne(float x, float i) {
    float a = 0.56 * sin(x * 0.0215 + onde + i * 0.17) + 0.3 * sin(x * 0.049 - onde * 1.4 + i * 0.33)
            + 0.46 * sin(x * 0.0105 + onde * 0.6 - i * 0.1);
    float dedans = passe * (1.0 - 0.35 * smoothstep(760.0, L, x));
    float force = mix(smoothstep(-120.0, 300.0, x), dedans, smoothstep(430.0, 545.0, x));
    return mix(YC + (i - 13.0) * PAS + 25.0 * force * a * bruit, ZERO, plat);
}

void main() {
    vec2 p = vec2(gauche, haut) + qt_TexCoord0 * taille;
    // la ligne la plus proche si rien n'ondulait ; une vague déplace de 4 lignes au plus
    float milieu = plat < 0.98 ? 13.0 + ((p.y - ZERO * plat) / (1.0 - plat) - YC) / PAS : 13.0;
    float large = plat < 0.98 ? 5.0 : 13.0;
    float a = 0.0;
    for (float i = max(0.0, ceil(milieu - large)); i <= min(26.0, milieu + large); i += 1.0) {
        float y = ligne(p.x, i), pente = ligne(p.x + 1.0, i) - y;
        float d = abs(p.y - y) / sqrt(1.0 + pente * pente);
        float e = (i - 13.0) / 7.5;
        float trait = clamp((0.575 - d) / pixel + 0.5, 0.0, 1.0) * (0.2 + 0.55 * exp(-e * e));
        a += trait * (1.0 - a);
    }
    a *= min(1.0, bruit * 1.15) * qt_Opacity;
    fragColor = vec4(encre.rgb * a, a);
}
