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

Je kunt in `instellingen.toml` ook zelf `[fase.4]` enzovoort toevoegen.

Wisselen: stop met `q`, zet het nieuwe getal in `fase.txt`, start opnieuw. Er komt vanzelf een back-up.

## Instellingen (`instellingen.toml`)
Wordt bij de eerste start aangemaakt. Per fase: verkenning, leersnelheid, stappen per ronde, epochs, aftrapkans en alle beloningen.
Aanpassen: stop met `q`, wijzig in Notepad, start opnieuw. Bij andere beloningen komt er vanzelf een back-up (`voor-aanpassing-...`).
Niets opnieuw te downloaden.

## Zelf beloningen en situaties maken
In `instellingen.toml` kun je blokken `[[fase.N.eigen_beloning]]` en `[[fase.N.situatie]]` toevoegen.
Alle mogelijkheden en voorbeelden staan in `uitleg-bouwdoos.txt` (naast het programma).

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
- `instellingen.toml`: gewichten en trainingswaarden
- `trainer/src/rewards.rs`: wat de beloningen doen
- `trainer/src/states.rs`: oefensituaties
- `trainer/src/lib.rs`: opbouw van de training

De code in `trainer/` valt onder dezelfde licentie als rlgymppo-rs (zie `LICENSE`).
