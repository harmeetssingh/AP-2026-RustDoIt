Scrivi il README.md di due Island del nostro progetto Rust (repo AP-2026-RustDoIt):
- islands/lucarchive-mesiano-island   (pacchetto: rustodit-lucarchive-island1, tipo MesianoIsland)
- islands/lucarchive-isla-de-muerta   (pacchetto: rustdoit-lucarchive-island2, tipo IslaDeMuerta)

Come riferimento di stile usa islands/tommasocattelan-granny/README.md e
islands/tommasocattelan-mother-in-law/README.md: stessa lingua (inglese), stesso tono
semplice, frasi brevi, elenco puntato con il grassetto all'inizio di ogni voce.
Voglio però qualcosa di più utile per chi gioca contro l'isola.

Regole:
1. Leggi prima src/lib.rs e i test di ogni isola. Ogni numero e ogni comportamento che
   scrivi deve venire dal codice (costanti come BERTH_SLOTS, WAIT_TIME, REPAIR_HP,
   FIRST_WAIT, FULL_WAIT, MIN_WEAKENING, MAX_WEAKENING) o da un test. Non inventare niente.
   Se il commento in cima a lib.rs e il codice non coincidono, vale il codice: segnalamelo
   a parte, non nel README.
2. Copri sempre: come si ottiene il Clue (attese, Clue indebolito e poi completo, cosa
   succede se la Ship se ne va prima), quanti berth ci sono, la riparazione dello scafo,
   ask_history, has_more_to_offer.
3. Struttura di ogni README:
   # <Nome dell'isola>
   Una frase che dice che tipo di isola è.
   ## How it plays        (elenco puntato, come Granny)
   ## At a glance         (tabella: Berths | First Clue | Full Clue | Repair | Leaving early)
   ## Playing against it  (2-4 righe per chi scrive una Ship: conviene fermarsi o no,
                           quando andarsene, rischi; per Isla de Muerta il campeggio e
                           il fatto che servono almeno due attaccanti per affondare una
                           Ship ormeggiata, se il codice lo conferma)
   ## Tests
   ```sh
   cargo test -p <nome del pacchetto>
   ```
   Indica anche cosa coprono i test (una riga).
4. Massimo circa 35 righe per README. Niente emoji, niente sezioni vuote, niente
   dettagli di implementazione interni (nomi di campi privati).
5. Non modificare nessun altro file.

Alla fine mostrami i due README e l'elenco delle eventuali discrepanze tra commenti e codice.
