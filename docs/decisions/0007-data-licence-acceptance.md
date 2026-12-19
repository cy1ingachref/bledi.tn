# 0007 — Data licence acceptance (2026-12-19)

## Decision

The owner accepts the remaining unresolved station provenance **for the
Greater Tunis pilot**, with the caveats below. This is a risk acceptance, not a
legal opinion and not a claim that an unknown source is licensed.

1. **76 unknown-source stops are accepted as unverified.** Their
   `license_status` remains `unknown-third-party` in the seed so the runtime
   and audits keep telling the truth about them; no source is invented. They
   may be used in the pilot because the owner explicitly accepts the risk.
2. **320 inferred `official-public` citations are accepted as provisional.**
   That is 266 stations whose source was inferred from publication/mode type
   and 54 SNCFT/ONCF stations resolved from the SNCFT position dataset
   (150 m tolerance, exact matches 25 m). The owner accepts them without
   line-by-line citations for the pilot. The attribution strings in
   `data/SOURCES.md` must still be carried wherever those records are shown.
3. **Quarantined rows stay excluded.** The 5 null-coordinate rows
   (`ain_drahem`, `srtgn_croisement_ghorfa_8e1674a84b`,
   `dl_bledi_curated_workbook_ajim`, `dl_bledi_curated_workbook_bir_mouzaina`,
   `dl_bledi_curated_workbook_douane_bir_mouzaina`) keep their coordinates
   nulled and are not served by the catalog; they remain for audit only.
4. **Djerba stays excluded.** The 223 `djerba_2017` (CC BY-SA 4.0) records are
   not merged into the open profile, per the 2026-12-05 owner decision.
5. **The historical import stays unused.** `data/seed_all_tunisia_routes.json`
   still contains Tunismapper-derived records and is not used by the runtime.
   No new feature may depend on it.
6. **ODbL still applies** to OSM-derived databases and derivatives; the
   attribution strings in `data/SOURCES.md` remain mandatory.

## Accepted unknown-source station ids

These are the 76 stations with `source: "unknown"` and
`license_status: "unknown-third-party"` in
`data/seed_all_tunisia_routes.tagged.json` at acceptance time:

  - kiosque_agil, cite_el_mechtel, sabra_amp_chatila, frechich, cit_el_hidhab, bab_sadoun, lansarine, lyc_e_menzeh6
  - cite_el_intilaka_7024, 20_mars_7030, kochbati_7071, bab_alioua_7079, ecole_zouhour4_7091, bouchoucha_7103, 20_mars_7104, bardo_7105
  - khaznadar_7109, artisanat_7110, denden_7111, mghira_7142, les_salines_7312, bab_saadoun_7348, moncef_bey_7363, stil_7364
  - mosqu_e_al_hawa_7390, 13_aout_7396, mohamed_v_7415, foyer_bardo_1_7427, ettadhamen_7557, bejawa_2_7602, tahar_sfar_7654, bir_el_bey_7658
  - el_mourouj_3_7780, ibn_sina_7801, protection_civile_7825, saidia_7842, boudria_7844, kiosque_7859, gare_routi_re_nord_7868, caf_el_haj_7871
  - fatouma_bourguiba_7878, soned_7883, r_sidence_yesmine_7887, ecole_primaire_7925, place_pasteur_7984, denden_8004, soned_8022, bardo_8075
  - cit_essalem_8077, carthage_hannibal_8206, sidi_salah_8217, le_kram_8237, goulette_neuve_8239, bab_laassal_8242, snit_8259, soned_8274
  - cit_essalem_8314, ben_mahmoud_8320, carthage_salambo_8327, carthage_byrsa_8328, carthage_dermech_8329, carthage_hannibal_8330, charle_nicole_7193, clinique_taoufik_7423
  - foyer_bardo_2_7426, caf_el_haj_7428, gorjani_7430, ecole_francaise_omarane_7444, moezeya_7544, cit_errafeha_7561, centre_de_formation_mghira_7821, pont_bizerte_glasse_7907
  - centre_ikram_7937, caserne_mannouba_8005, frigo_8114, foyer_omrane_sup_rieur_8280

## Scope and review

- Applies only to the Greater Tunis pilot and the datasets currently in this
  repository; it is not a blanket approval for future third-party data.
- If any of these records later receive a confirmed source, re-tag them in
  `scripts/tag_provenance.py` and regenerate the seeds with the pinned
  checksums in `scripts/verify_seed.py`.
- This decision closes the data-licence gate for the pilot in ADR 0004. Legal
  review of public-facing terms/privacy remains a separate owner gate.
