# OpenCalc reference examples

Each line below is a test in `crates/opencalc-core/tests/reference.rs`. The expected values were worked out by hand from the formula in the second column, so they can be checked with a pocket calculator. Material constants are the reference values the app uses: ρ(Cu, 20 °C) = 0.017241 Ω·mm²/m, ρ(Al, 20 °C) = 0.028264 Ω·mm²/m, α(Cu) = 0.00393 1/K, α(Al) = 0.00403 1/K. √3 = 1.7320508…

"Exact" means compared to the hand result to 1e-9 relative; other values are compared to the number of digits shown.

| Test | Formula | Input | Expected |
|---|---|---|---|
| `ohm_current_230v_over_4k7_is_48_94_ma` | I = U / R | U = 230 V, R = 4.7 kΩ | I = 230 / 4700 = 0.0489362 A, shown "48.94 mA"; conversion line "R = 4.7 kΩ = 4,700 Ω" |
| `ohm_voltage_10_ohm_times_2_5_a_is_25_v` | U = R · I | R = 10 Ω, I = 2.5 A | 25 V exact, shown "25.00 V" |
| `ohm_resistance_12_v_over_500_ma_is_24_ohm` | R = U / I | U = 12 V, I = 500 mA | 24 Ω exact |
| `power_three_formulas` | P = U·I, P = I²·R, P = U²/R | 230 V · 10 A; 2 A, 50 Ω; 230 V, 52.9 Ω | 2300 W; 200 W; 52900 / 52.9 = 1000 W, shown "1.000 kW" |
| `resistors_series_100_220_330_is_650_and_parallel_is_6600_over_116` | R = ΣRᵢ; 1/R = Σ1/Rᵢ | 100 Ω, 220 Ω, 0.33 kΩ | series 650 Ω; G = 116/6600 S, R = 6600/116 = 56.897 Ω, shown "56.90 Ω" |
| `resistors_need_two_to_twenty_values` | | 1 value; 21 values; one value −5 Ω | each rejected at the field |
| `frequency_50_hz_is_20_ms_and_2_5_ms_is_400_hz` | T = 1/f, ω = 2πf | f = 50 Hz; T = 2.5 ms | T = 20 ms ("20.00 ms"), ω = 100π; f = 400 Hz |
| `single_phase_230_v_10_a_cos_0_8` | S = U·I, P = S·cos φ, Q = S·sin φ | 230 V, 10 A, cos φ = 0.8 | S = 2300 VA, P = 1840 W, Q = 2300 · 0.6 = 1380 var ("1.380 kvar"), φ = 36.8699° |
| `single_phase_current_from_2_kw_at_230_v_cos_0_9` | I = P / (U·cos φ) | 2 kW, 230 V, 0.9 | I = 2000 / 207 = 9.662 A; S = 2000/0.9; Q = S·√0.19 |
| `three_phase_400_v_16_a_cos_0_85_star_and_delta` | S = √3·U·I; Y: U_ph = U/√3, I_ph = I; Δ: U_ph = U, I_ph = I/√3 | 400 V, 16 A, 0.85 | S = 6400·√3 = 11085.125 VA, P = 9422.356 W, Q = 5839.45 var; star U_ph = 230.940 V, I_ph = 16 A; delta U_ph = 400 V, I_ph = 9.237604 A; P is the same for both |
| `three_phase_current_from_11_kw` | I = P / (√3·U·cos φ) | 11 kW, 400 V, 0.85 | 18.67898 A |
| `three_phase_power_is_sqrt3_times_single_phase_at_the_same_u_and_i` | | 400 V, 16 A, 0.85 in both | P₃ / P₁ = √3 exact |
| `impedance_40_ohm_and_30_ohm_is_50_ohm` | Z = √(R² + X²), φ = atan2(X, R) | R = 40 Ω, X = ±30 Ω; R = 0, X = −30 Ω | Z = 50 Ω, φ = ±36.8699°, cos φ = 0.8; φ = −90°; R = X = 0 and R < 0 rejected |
| `reactance_10_uf_and_100_mh_at_50_hz` | X_C = 1/(2πfC), X_L = 2πfL | 50 Hz, 10 µF; 50 Hz, 100 mH | 318.309886 Ω; 31.4159265 Ω |
| `power_factor_correction_50_kw_from_0_7_to_0_95` | Q_C = P·(tan φ₁ − tan φ₂); Δ: C = Q_C/(3ωU²); Y: C = Q_C/(ωU²); single: C = Q_C/(ωU²) | 50 kW, 0.7 → 0.95, 400 V, 50 Hz | tan φ₁ = 1.0202041, tan φ₂ = 0.3286841, Q_C = 34576 var ("34.58 kvar"), C(Δ) = 229.3 µF, C(Y) = 3 · C(Δ), single-phase at 230 V C = 2.08051 mF; target below the present cos φ (0.9 → 0.8) rejected |
| `copper_100_m_2_5_mm2_at_70_c` | R₂₀ = ρ·ℓ/A, R_θ = R₂₀·(1 + α(θ − 20)) | Cu, 100 m, 2.5 mm², 70 °C | R₂₀ = 0.68964 Ω, R₇₀ = 0.68964 · 1.1965 = 0.825154 Ω ("825.2 mΩ") |
| `aluminium_50_m_16_mm2_at_20_c` | as above | Al, 0.05 km, 16 mm², 20 °C | 0.088325 Ω, no correction at 20 °C |
| `custom_conductor_and_temperature_range` | as above | ρ = 0.0175, α = 0.004, 10 m, 1.5 mm² | R₂₀ = 0.116667 Ω; θ = 250 °C rejected (range −50 to 200 °C) |
| `voltage_drop_single_and_three_phase` | ΔU = k·ℓ·I·(R′cos φ + X′sin φ), k = 2 (single) or √3 (three), Δu = ΔU/U_n | 50 m, 20 A, R′ = 1.83 Ω/km, X′ = 0.08 Ω/km, cos φ = 0.9 | sin φ = 0.435890; single at 230 V: ΔU = 3.363742 V, Δu = 1.462 %; three at 400 V: ΔU_3/ΔU_1 = √3/2, Δu = 0.728272 % |
| `voltage_drop_resistive_100_m_10_a_7_41_ohm_per_km` | k = 2, X′ = 0, cos φ = 1 | 100 m, 10 A, 7.41 Ω/km, 230 V | ΔU = 14.82 V, Δu = 6.443478 % |
| `short_circuit_loop_and_three_phase` | I_k = U₀/Z_s; I_k3 = c·U_n/(√3·Z_k) | 230 V, 0.5 Ω; c = 1.1, 400 V, 50 mΩ | 460 A; 440 / (√3 · 0.05) = 5080.682369 A ("5.081 kA"); c missing is an error (no hidden default) |
| `energy_and_cost` | E = P·t; K = E·tariff | 2 kW, 3.5 h; 60 W, 30 min; 7 kWh at 27.5 Rp./kWh; 250 kWh at 0.32 EUR/kWh; 1234.5 kWh at 30 ct/kWh | 7 kWh ("7.000 kWh"); 30 Wh; 1.925 → "1.93 CHF"; "80.00 EUR"; "370.35 EUR" |

## Everyday calculations

These are in `crates/opencalc-core/tests/everyday.rs`. Each test also checks the refused inputs.

| Test | Input | Expected |
|---|---|---|
| `transformer_from_turns_and_from_voltages` | 230 V, 920:48 turns, 5 A; 400 V to 230 V, 800 turns, 10 A | ü = 19.1667, U₂ = 12 V, I₁ = 6/23 A, S = 60 VA = U₁·I₁; N₂ = 460, I₁ = 5.75 A, S = 2.3 kVA; 0 or 10.5 turns refused |
| `motor_current_three_and_single_phase` | 7.5 kW, 88 %, 0.82, 400 V three-phase; 1.5 kW, 80 %, 0.9, 230 V | P₁ = 8.523 kW, I = 15.00 A, and back √3·U·I·cos φ·η = 7500 W; P₁ = 1875 W, I = 1875/207 = 9.058 A; η = 0 or 101 % refused |
| `color_bands_to_resistance` | yellow violet red gold; orange red white gold brown red; brown black black silver violet | 4.7 kΩ, 4465 to 4935 Ω; 32.9 Ω, 32.571 Ω, 1.645 mΩ/K; 1 Ω; black as first band refused |
| `resistance_to_color_bands` | 4.8 kΩ E24; 47.5 kΩ E96; 0.22 Ω | 4.7 kΩ, −2.083 %; yellow violet green red brown; red red silver gold; three digits on 4 bands and values without a multiplier band refused |
| `color_code_round_trip_for_every_series` | all values of E6 to E96 | bands decode to the same value |
| `led_series_resistor_uses_the_next_higher_value` | 12 V, 3 × 2 V, 20 mA, E12; 5 V, 3.2 V, 15 mA, E24 | 300 Ω → 330 Ω, 18.18 mA, 109.1 mW; 120 Ω → 120 Ω, 27 mW; U_S ≤ n·U_F refused |
| `voltage_divider_open_and_loaded` | 12 V, 10 k/10 k, open and with 10 kΩ; 24 V, 2.2 k/1 k with 4.7 kΩ | 6 V; 4 V, −33.33 %, 0.8 mA; 6.543 V (Thevenin: 7.5 V, 687.5 Ω) |
| `standby_cost_per_year` | 2.5 W, 20 h, 365 d, 27.5 Rp.; 1 W, 24 h, 0.30 EUR | 18.25 kWh, 5.02 CHF; 8.76 kWh, 2.63 EUR; 25 h a day and 367 days refused |
| `battery_runtime_and_capacity` | 100 Ah, 12 V, 60 W, 80 %, 90 %; 18.5 Wh or 5000 mAh at 3.7 V, 5 W, 100 %, 85 %; 24 V, 50 W, 8 h, 50 %, 80 % | 14.4 h, and back 100 Ah; 3.145 h both ways; 1000 Wh = 41.67 Ah |
| `electric_car_charging` | 60 kWh, 20 to 80 %, 11 kW, 10 %, 30 Rp.; 77 kWh, 10 to 100 %, 3.7 kW, 0 %, 0.25 EUR | 36 kWh, 40 kWh, 3.636 h, 12.00 CHF; 69.3 kWh, 18.73 h, 17.33 EUR; end ≤ start and 100 % losses refused |
| `solar_yield_and_payback` | 10 kW, 950 kWh/kW, 30 %, 30/10 Rp., 19 800, 200 a year; 5 kW, 1000, 50 %, 25/8 ct, 16 500 | 9500 kWh, 1320 a year, 15 a; 825 a year, 20 a; no benefit and mixed currencies refused |
| `results_outside_the_number_range_are_an_error` | (10²⁰⁰ A)² · 1 Ω | error, no result |

What if, CSV, Compare and old project files are checked in `tests/study.rs`.

## Edge cases

| Test | What is checked |
|---|---|
| `zero_and_negative_inputs_are_rejected` | U = 0, −1 and "−5" (Unicode minus) rejected with "Voltage must be greater than 0."; cos φ = 0 and 1.2 rejected; X′ = −0.1 Ω/km rejected; t = 0 h rejected; no steps are produced |
| `units_of_another_quantity_and_bad_numbers_are_rejected` | `A` and `kA` for a voltage (message lists `mV, V, kV`), `kVA` for an active power, `12x` ("not a number"); an empty field is reported as `required`, not as an error |
| `decimal_comma_only_in_german` | "0,8" is accepted in German and rejected in English; in English "1,230" is 1230 |
| `every_catalogue_example_calculates` | every calculation and mode calculates with its example values (lists with 100 Ω and 220 Ω), has given values, results and assumptions, finite steps and the disclaimer |
| `digits_setting_changes_only_the_final_rounding` | 2, 4, 6 significant digits give "49 mA", "48.94 mA", "48.9362 mA"; 99 is clamped to 8 |

Unit layer tests (`src/units.rs`, 4): aliases (`kOhm`, `uF`, `mm2`, `kVAr`, `Ohm*mm2/m`), units of another quantity rejected, prefix conversion factors, automatic prefix choice for results. Number tests (`src/num.rs`, 7): de-CH and en-GB grouping, significant digits with trailing zeros, intermediate values, half-up rounding on the decimal value, powers of ten for very small or large values, `≈` versus `=`, parsing in both locales.
