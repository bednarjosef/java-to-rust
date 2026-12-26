package slice;

import java.nio.file.Path;
import java.util.List;
import org.crforge.core.battle.data.GameTables;
import org.crforge.core.battle.match.LadderMatch;
import org.crforge.core.battle.unit.Standard1v1Battle;
import org.crforge.core.battle.unit.WorldEntity;

/** A battle between two decks of made-up cards, each side playing what it can pay for. */
public class Main {
    static final List<String> BLUE = List.of("Walkers", "Slingers", "Ram", "Flyer", "Hut", "Rocks", "Mist", "Giant");
    static final List<String> RED = List.of("Slingers", "Giant", "Walkers", "Rocks", "Flyer", "Ram", "Mist", "Hut");

    public static void main(String[] args) {
        GameTables tables = GameTables.load(Path.of(args[0]));
        int steps = Integer.parseInt(args[1]);
        Standard1v1Battle battle = new Standard1v1Battle(tables, 11);
        battle.addPlayerData(1);
        battle.addPlayerData(1);
        LadderMatch match = battle.startLadderMatch(BLUE, RED, 0, 0);
        int plays = 0;
        for (int step = 0; step < steps && !match.isOver(); step++) {
            battle.getBattle().step();
            if (step % 40 == 39) {
                for (int side = 0; side < 2; side++) {
                    List<String> deck = side == 0 ? BLUE : RED;
                    // It saves for what is dear.
                    if (match.side(side).wholeElixir() < 6) {
                        continue;
                    }
                    for (int i = 0; i < deck.size(); i++) {
                        String card = deck.get((plays * 3 + i) % deck.size());
                        if (match.gate(side, match.deckIndex(side, card), battle.getBattle().getTick()) != 0) {
                            continue;
                        }
                        int x = plays % 3 == 0 ? 3500 : plays % 3 == 1 ? 14500 : 9000;
                        int y = side == 0 ? 9500 + plays % 5 * 1000 : 22500 - plays % 5 * 1000;
                        battle.submit(battle.getWorld().getRecords().card(card), 11, side, x, y, card + "_" + plays);
                        System.out.println("step " + step + ": side " + side + " plays " + card);
                        plays++;
                        break;
                    }
                }
            }
            if (step % 100 == 0) {
                System.out.println("step " + step + ": elixir " + match.side(0).wholeElixir() + " " + match.side(1).wholeElixir()
                        + ", crowns " + match.crowns(0) + " " + match.crowns(1));
                for (WorldEntity entity : battle.getWorld().present()) {
                    System.out.println("  " + entity.name() + " " + entity.side() + " " + entity.x() + " " + entity.y());
                }
            }
        }
        System.out.println("winner " + match.getWinner());
    }
}
