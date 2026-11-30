# rlbot-ai-snel

1v1 Rocket League bot trainen met [rlgymppo-rs](https://github.com/VirxEC/rlgymppo_rs). GitHub test en bouwt het Windows-programma.

## Installeren
1. Tabblad **Actions** → laatste geslaagde **build** → onderaan **rlbot-ai-windows** downloaden.
2. Alles uitpakken in je bestaande map (dan hoeft PyTorch niet opnieuw) en bestanden vervangen.
3. Dubbelklik `start.bat`. Stoppen en opslaan: `q`. Tussendoor opslaan: `s`.

## Fases (`fase.txt`)
Bij de eerste start wordt `fase.txt` aangemaakt met `1`.

- `1` bal raken
- `2` scoren
- `3` pro-trucs

Wisselen: stop met `q`, zet het nieuwe getal in `fase.txt`, start opnieuw. Er komt vanzelf een back-up.

## Spelen
1. Download **rlbot-ai-speler** (zelfde Actions-pagina) en pak uit in de trainingsmap, naast `start.bat`.
2. Dubbelklik `speel.bat`. Jij speelt blauw, de bot oranje; hij neemt het nieuwste checkpoint.

Alleen offline, met Easy Anti-Cheat uit. Nodig: RLBot v5 en je bestaande Python-omgeving.
Gaat de bot niet bewegen, kijk dan in `speler/speler-fout.txt`.

## Back-ups
- `checkpoints/`: de laatste 10, elke 10 miljoen steps.
- `backups/`: elke 100 miljoen steps en voor elke fase-wissel; wordt nooit automatisch gewist.

Terugzetten: stop, verplaats de mappen uit `checkpoints` ergens anders heen, kopieer de genummerde map uit de back-up naar `checkpoints`.

## Waar staat wat
- `trainer/src/rewards.rs`: beloningen en gewichten
- `trainer/src/states.rs`: oefensituaties
- `trainer/src/lib.rs`: trainingsinstellingen

De code in `trainer/` valt onder dezelfde licentie als rlgymppo-rs (zie `LICENSE`).
