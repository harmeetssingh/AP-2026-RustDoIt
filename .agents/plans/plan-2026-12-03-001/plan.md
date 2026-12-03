Inizio creazione della prima isola. Innanzitutto costruire:
1) struct Cell -> indica le celle della mappa. Sarà rappresentata da 3 coordinate
2) enum Clue -> permettera di capire l'indizio che avrà l'isola
3) enum Axis -> indica gli assi della mappa

per le 2 struct le funzioni saranno:
1) Cell: new(a1, a2, a3) -> Crea una nuova cella
         neighbors(self) -> Crea le celle vicine e le ritorna sotto forma di array (alto dx, dx, basso dx, basso sx, sx, alto sx)
         distance(self, other) -> funzione utilizzata per calcolare la distanza tra 2 celle che permette di capire se un indizio rispetta o meno le celle
2) Clue: holds(self, cell)
         weaken(self, step, sea_cells) -> indebolimento dell'indizio