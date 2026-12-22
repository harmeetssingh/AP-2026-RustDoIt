Lavora nella repo AP-2026-RustDoIt, partendo dall'ultimo main.

Segui AGENTS.md per tutto il workflow, in particolare le dichiarazioni sull'uso dell'AI:
- crea la cartella .agents/plans/plan-<yyyy-MM-dd>-<NNN>/ con il prossimo numero libero;
- salva questo prompt parola per parola in initial-prompt.md;
- prima di scrivere codice scrivi plan.md;
- alla fine scrivi result.md con le modifiche, le verifiche fatte e tutte le domande e risposte della conversazione.
Rispetta anche le altre regole di AGENTS.md: non modificare codice scritto da altri utenti git, doc comment su ogni item pubblico, niente panic non documentati, commit atomici e convenzionali.

Compito: crea ship/tests/contract.rs, i test di integrazione del contratto tra la nave (crate rustdoit-ship) e l'Admiralty. Controllano che la nave rispetti il protocollo, non la sua strategia.

Stile, più importante della brevità:
- Il file deve essere leggibile e auto-descrittivo: chi lo apre deve capire il contratto della nave leggendo solo i nomi dei test e i loro doc comment.
- Ogni test ha un nome che dice la regola che controlla e un doc comment di una o due righe con la regola e, se c'è, la sezione di main.pdf o protocol.pdf da cui viene.
- Metti i passaggi ripetuti in helper con nomi chiari, per esempio: start_ship() che crea i canali e lancia la nave nel suo thread, send_welcome(), open_round(round), expect_submit(round) che aspetta il Submit e controlla round e token, finish_game(), assert_ship_stops(handle).
- Ogni test segue la stessa forma: preparazione, cosa fa l'Admiralty, cosa deve fare la nave.
- Niente numeri magici: costanti con nome per timeout, raggio della mappa e numero di round.

Vincoli tecnici:
- Usa solo l'API pubblica: rustdoit_ship::RustDoItShip, il trait ShipTrait e i canali del Common Code. Cerca nel crate messages la funzione che crea i channel manager per Admiralty e navi, e guarda come la usano ship/tests/bench/mod.rs e i test del Common Code.
- La nave gira nel suo thread con thread::spawn(move || RustDoItShip::new(channels).run()). Il test fa la parte dell'Admiralty.
- Mappa piccola costruita a mano (per esempio un disco di raggio 4 tutto Clear con DefaultMap::try_new) e Params::default() con with_archipelago_radius.
- Nessuna dipendenza nuova. Non toccare file diversi da ship/tests/contract.rs.
- Ogni attesa ha un timeout con nome (per esempio 2 secondi): nessun test resta appeso. Niente test flaky: nessun risultato deve dipendere dall'ordine in cui si svegliano i thread.

Test da scrivere (almeno questi; aggiungine altri se il protocollo ne suggerisce di utili):
1. answers_hold_when_a_round_opens_before_welcome: un RoundOpen prima del Welcome riceve un Submit con Action::Hold, lo stesso round e lo stesso token.
2. answers_every_round_once_with_its_round_and_token: dopo il Welcome, per 10 round l'Admiralty manda RoundOpen e poi un RoundResult vuoto; per ogni RoundOpen la nave manda esattamente un Submit con round e token di quel round.
3. answers_within_the_deadline: con un deadline_ms corto (per esempio 100 ms) il Submit arriva prima della scadenza, in ogni round.
4. stops_after_game_over: dopo un GameOver il thread della nave termina entro il timeout, senza panic.
5. stops_when_the_admiralty_hangs_up: se l'Admiralty chiude i suoi canali (drop del suo lato), run termina senza panic.
6. ignores_a_round_result_without_a_round_open: un RoundResult per un round mai aperto non provoca né un Submit né un panic, e il round seguente riceve la sua risposta normale.
7. survives_a_second_welcome: un secondo Welcome a partita iniziata non fa andare la nave in panic, e la nave continua a rispondere a ogni RoundOpen.
8. sends_valid_mail_only: in tutti i Submit dei test sopra la outbox rispetta i limiti del protocollo (MAX_LETTERS, MAX_CLUES, MAX_CHARACTERS del Common Code) e non è mai indirizzata alla nave stessa.

Prima di finire devono passare:
- cargo fmt --all -- --check
- cargo clippy --workspace --all-targets -- -D warnings
- cargo test --workspace
Se un test fallisce per colpa del codice della nave e non del test, non correggere la nave: lascia il test, marcalo #[ignore = "<motivo>"] e descrivi il problema in result.md con i passi per riprodurlo.

Alla fine fai un commit sul branch nuovo test/feat-contract, con un messaggio tipo "test(ship): add contract tests". Non fare push e non aprire PR: lo faccio io.
