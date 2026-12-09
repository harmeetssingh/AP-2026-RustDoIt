Creazione dell'errore MoorRejection per gestire gli errori su ormeggi delle navi.
Creata la struct per tenere in memoria quale nave ha visitato l'isola con tutte le info.
Creazione del trait Island con le seguenti funzioni:
    - name -> nome dell'isola
    - max_berths -> posti di ormeggio
    - can_moore -> indica se una nave può ormeggiare
    - on_moore -> ormeggia la nave o ti da un errore
    - on_leave -> partenza di una nave
    -remaining_wait -> turni rimanenti per dare un indizio
Creato il registro per gestire le singole iterazioni nave-isola con tutte le info.
Iniziata la creazione della prima isola (Isola1) con l'impl Island for Isola1.

Usi IA:
    - Dammi una idea di isola
    - Correzione degli errori di compilazione