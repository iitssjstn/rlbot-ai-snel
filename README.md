# rlbot-ai-snel

Snelheidstest van [rlgymppo-rs](https://github.com/VirxEC/rlgymppo_rs) (1v1, 3x512). GitHub bouwt het Windows-programma.

1. Tabblad **Actions** → laatste geslaagde **build** → onderaan **rlbot-snel-windows** downloaden.
2. Uitpakken (bijvoorbeeld op E:\), reken op ongeveer 10 GB vrij.
3. Stop de Python-training met `q`.
4. Dubbelklik `start.bat`. De eerste keer wordt PyTorch gedownload.
5. Laat ongeveer 5 minuten draaien en kijk bij `Throughput/overall`. Stoppen met `q`.

`trainer/lib.rs` is afgeleid van rlgymppo-rs en valt onder dezelfde licentie (zie `LICENSE`).
