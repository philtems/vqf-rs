/*
 * Generate src/tables.rs from an FFmpeg source tree.
 *
 *   gcc -O2 -I. tools/gen_tables.c -o /tmp/gen_tables -lm
 *   /tmp/gen_tables > src/tables.rs
 *
 * Then prepend the inner attributes documented in docs/development.md.
 */
#include <stdio.h>
#include <stdint.h>
#include <stddef.h>
#include <string.h>
#include <math.h>
#include "libavcodec/twinvq_data.h"
#include "libavcodec/metasound_twinvq_data.h"

static void emit_i16(const char *name, const int16_t *v, size_t n) {
    printf("pub(crate) static %s: [i16; %zu] = [", name, n);
    for (size_t i = 0; i < n; i++) {
        if (i % 16 == 0) printf("\n    ");
        printf("%d,", (int)v[i]);
    }
    printf("\n];\n\n");
}

static void emit_u16(const char *name, const uint16_t *v, size_t n) {
    printf("pub(crate) static %s: [u16; %zu] = [", name, n);
    for (size_t i = 0; i < n; i++) {
        if (i % 16 == 0) printf("\n    ");
        printf("%u,", (unsigned)v[i]);
    }
    printf("\n];\n\n");
}
static void emit_u8(const char *name, const uint8_t *v, size_t n) {
    printf("pub(crate) static %s: [u8; %zu] = [", name, n);
    for (size_t i = 0; i < n; i++) {
        if (i % 24 == 0) printf("\n    ");
        printf("%u,", (unsigned)v[i]);
    }
    printf("\n];\n\n");
}
static void emit_f32(const char *name, const float *v, size_t n) {
    printf("pub(crate) static %s: [f32; %zu] = [", name, n);
    for (size_t i = 0; i < n; i++) {
        if (i % 8 == 0) printf("\n    ");
        char buf[64];
        snprintf(buf, sizeof(buf), "%.9g", (double)v[i]);
        if (!strchr(buf, '.') && !strchr(buf, 'e') && !strchr(buf, 'E'))
            printf("%s.0,", buf);
        else
            printf("%s,", buf);
    }
    printf("\n];\n\n");
}
#define EI(f, N) emit_i16(N, tab.f, sizeof(tab.f)/sizeof(tab.f[0]))
#define EF(f, N) emit_f32(N, tab.f, sizeof(tab.f)/sizeof(tab.f[0]))

int main(void) {
    EI(fcb08l, "TAB_FCB08L");
    EI(fcb08m, "TAB_FCB08M");
    EI(fcb08s, "TAB_FCB08S");
    EI(shape08, "TAB_SHAPE08");
    EI(cb0808l0, "TAB_CB0808L0");
    EI(cb0808l1, "TAB_CB0808L1");
    EI(cb0808s0, "TAB_CB0808S0");
    EI(cb0808s1, "TAB_CB0808S1");
    EI(cb0808m0, "TAB_CB0808M0");
    EI(cb0808m1, "TAB_CB0808M1");
    EI(cb1108l0, "TAB_CB1108L0");
    EI(cb1108l1, "TAB_CB1108L1");
    EI(cb1108m0, "TAB_CB1108M0");
    EI(cb1108m1, "TAB_CB1108M1");
    EI(cb1108s0, "TAB_CB1108S0");
    EI(cb1108s1, "TAB_CB1108S1");
    EI(fcb11l, "TAB_FCB11L");
    EI(fcb11m, "TAB_FCB11M");
    EI(fcb11s, "TAB_FCB11S");
    EI(shape11, "TAB_SHAPE11");
    EI(cb1110l0, "TAB_CB1110L0");
    EI(cb1110l1, "TAB_CB1110L1");
    EI(cb1110m0, "TAB_CB1110M0");
    EI(cb1110m1, "TAB_CB1110M1");
    EI(cb1110s0, "TAB_CB1110S0");
    EI(cb1110s1, "TAB_CB1110S1");
    EI(fcb16l, "TAB_FCB16L");
    EI(fcb16m, "TAB_FCB16M");
    EI(fcb16s, "TAB_FCB16S");
    EI(shape16, "TAB_SHAPE16");
    EI(cb1616l0, "TAB_CB1616L0");
    EI(cb1616l1, "TAB_CB1616L1");
    EI(cb1616m0, "TAB_CB1616M0");
    EI(cb1616m1, "TAB_CB1616M1");
    EI(cb1616s0, "TAB_CB1616S0");
    EI(cb1616s1, "TAB_CB1616S1");
    EI(cb2220l0, "TAB_CB2220L0");
    EI(cb2220l1, "TAB_CB2220L1");
    EI(cb2220m0, "TAB_CB2220M0");
    EI(cb2220m1, "TAB_CB2220M1");
    EI(cb2220s0, "TAB_CB2220S0");
    EI(cb2220s1, "TAB_CB2220S1");
    EI(fcb22l_1, "TAB_FCB22L_1");
    EI(fcb22m_1, "TAB_FCB22M_1");
    EI(fcb22s_1, "TAB_FCB22S_1");
    EI(shape22_1, "TAB_SHAPE22_1");
    EI(cb2224l0, "TAB_CB2224L0");
    EI(cb2224l1, "TAB_CB2224L1");
    EI(cb2224m0, "TAB_CB2224M0");
    EI(cb2224m1, "TAB_CB2224M1");
    EI(cb2224s0, "TAB_CB2224S0");
    EI(cb2224s1, "TAB_CB2224S1");
    EI(fcb22l_2, "TAB_FCB22L_2");
    EI(fcb22m_2, "TAB_FCB22M_2");
    EI(fcb22s_2, "TAB_FCB22S_2");
    EI(shape22_2, "TAB_SHAPE22_2");
    EF(lsp22_2, "TAB_LSP22_2");
    EI(cb2232l0, "TAB_CB2232L0");
    EI(cb2232l1, "TAB_CB2232L1");
    EI(cb2232m0, "TAB_CB2232M0");
    EI(cb2232m1, "TAB_CB2232M1");
    EI(cb2232s0, "TAB_CB2232S0");
    EI(cb2232s1, "TAB_CB2232S1");
    EI(cb4440l0, "TAB_CB4440L0");
    EI(cb4440l1, "TAB_CB4440L1");
    EI(cb4440m0, "TAB_CB4440M0");
    EI(cb4440m1, "TAB_CB4440M1");
    EI(cb4440s0, "TAB_CB4440S0");
    EI(cb4440s1, "TAB_CB4440S1");
    EI(fcb44l, "TAB_FCB44L");
    EI(fcb44m, "TAB_FCB44M");
    EI(fcb44s, "TAB_FCB44S");
    EI(shape44, "TAB_SHAPE44");
    EI(cb4448l0, "TAB_CB4448L0");
    EI(cb4448l1, "TAB_CB4448L1");
    EI(cb4448m0, "TAB_CB4448M0");
    EI(cb4448m1, "TAB_CB4448M1");
    EI(cb4448s0, "TAB_CB4448S0");
    EI(cb4448s1, "TAB_CB4448S1");

    emit_u16("BARK_TAB_L08_512", bark_tab_l08_512, sizeof(bark_tab_l08_512)/sizeof(bark_tab_l08_512[0]));
    emit_u16("BARK_TAB_L11_512", bark_tab_l11_512, sizeof(bark_tab_l11_512)/sizeof(bark_tab_l11_512[0]));
    emit_u16("BARK_TAB_L16_1024", bark_tab_l16_1024, sizeof(bark_tab_l16_1024)/sizeof(bark_tab_l16_1024[0]));
    emit_u16("BARK_TAB_L22_1024", bark_tab_l22_1024, sizeof(bark_tab_l22_1024)/sizeof(bark_tab_l22_1024[0]));
    emit_u16("BARK_TAB_L22_512", bark_tab_l22_512, sizeof(bark_tab_l22_512)/sizeof(bark_tab_l22_512[0]));
    emit_u16("BARK_TAB_L44_2048", bark_tab_l44_2048, sizeof(bark_tab_l44_2048)/sizeof(bark_tab_l44_2048[0]));
    emit_u16("BARK_TAB_M08_256", bark_tab_m08_256, sizeof(bark_tab_m08_256)/sizeof(bark_tab_m08_256[0]));
    emit_u16("BARK_TAB_M11_256", bark_tab_m11_256, sizeof(bark_tab_m11_256)/sizeof(bark_tab_m11_256[0]));
    emit_u16("BARK_TAB_M16_512", bark_tab_m16_512, sizeof(bark_tab_m16_512)/sizeof(bark_tab_m16_512[0]));
    emit_u16("BARK_TAB_M22_256", bark_tab_m22_256, sizeof(bark_tab_m22_256)/sizeof(bark_tab_m22_256[0]));
    emit_u16("BARK_TAB_M22_512", bark_tab_m22_512, sizeof(bark_tab_m22_512)/sizeof(bark_tab_m22_512[0]));
    emit_u16("BARK_TAB_M44_512", bark_tab_m44_512, sizeof(bark_tab_m44_512)/sizeof(bark_tab_m44_512[0]));
    emit_u16("BARK_TAB_S08_64", bark_tab_s08_64, sizeof(bark_tab_s08_64)/sizeof(bark_tab_s08_64[0]));
    emit_u16("BARK_TAB_S11_64", bark_tab_s11_64, sizeof(bark_tab_s11_64)/sizeof(bark_tab_s11_64[0]));
    emit_u16("BARK_TAB_S16_128", bark_tab_s16_128, sizeof(bark_tab_s16_128)/sizeof(bark_tab_s16_128[0]));
    emit_u16("BARK_TAB_S22_128", bark_tab_s22_128, sizeof(bark_tab_s22_128)/sizeof(bark_tab_s22_128[0]));
    emit_u16("BARK_TAB_S44_128", bark_tab_s44_128, sizeof(bark_tab_s44_128)/sizeof(bark_tab_s44_128[0]));
    emit_f32("LSP8", ff_metasound_lsp8, sizeof(ff_metasound_lsp8)/sizeof(ff_metasound_lsp8[0]));
    emit_f32("LSP11", ff_metasound_lsp11, sizeof(ff_metasound_lsp11)/sizeof(ff_metasound_lsp11[0]));
    emit_f32("LSP16", ff_metasound_lsp16, sizeof(ff_metasound_lsp16)/sizeof(ff_metasound_lsp16[0]));
    emit_f32("LSP22", ff_metasound_lsp22, sizeof(ff_metasound_lsp22)/sizeof(ff_metasound_lsp22[0]));
    emit_f32("LSP44", ff_metasound_lsp44, sizeof(ff_metasound_lsp44)/sizeof(ff_metasound_lsp44[0]));
    emit_u8("TAB7_FLAT", &tab7[0][0], sizeof(tab7)/sizeof(tab7[0][0]));
    emit_u8("TAB8_FLAT", &tab8[0][0], sizeof(tab8)/sizeof(tab8[0][0]));
    emit_u8("TAB9_FLAT", &tab9[0][0], sizeof(tab9)/sizeof(tab9[0][0]));
    emit_u8("TAB10_FLAT", &tab10[0][0], sizeof(tab10)/sizeof(tab10[0][0]));
    emit_u8("TAB11_FLAT", &tab11[0][0], sizeof(tab11)/sizeof(tab11[0][0]));
    emit_u8("TAB12_FLAT", &tab12[0][0], sizeof(tab12)/sizeof(tab12[0][0]));
    return 0;
}
