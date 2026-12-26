import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Walkers on a grid. Whoever moves one tells the grid's size and how to ask for water, always the
 * same, and several parts of the game look for a walker by its number, each through a host of its own.
 */
public class CellsForWalkers {
    static final int CELL = 10;

    interface WaterTest {
        boolean wet(int col, int row);
    }

    interface HookHost {
        Walker walker(int id);

        void pulled(Walker walker, int by);
    }

    interface BombHost {
        Walker walker(int id);

        int side(Walker walker);
    }

    record Grid(int width, int height, int riverRow) {
        boolean water(int col, int row) {
            return row == riverRow && col % 4 != 1;
        }
    }

    static final class Walker {
        final int id;
        final int team;
        int x;
        int y;
        int health = 20;
        Walker target;
        Walker chasedBy;

        Walker(int id, int team, int x, int y) {
            this.id = id;
            this.team = team;
            this.x = x;
            this.y = y;
        }
    }

    static final class Hook {
        private final HookHost host;
        private final int caught;
        private int left;

        Hook(HookHost host, int caught, int left) {
            this.host = host;
            this.caught = caught;
            this.left = left;
        }

        boolean pull() {
            Walker walker = host.walker(caught);
            if (walker == null || left <= 0) {
                return false;
            }
            left--;
            host.pulled(walker, 7);
            return true;
        }
    }

    static final class Bomb {
        private final BombHost host;
        private final int under;

        Bomb(BombHost host, int under) {
            this.host = host;
            this.under = under;
        }

        int burst(int team) {
            Walker walker = host.walker(under);
            if (walker == null || host.side(walker) == team) {
                return 0;
            }
            walker.health -= 6;
            return 6;
        }
    }

    static final class Game implements HookHost, BombHost {
        final Grid grid = new Grid(9, 12, 5);
        final Map<Integer, Walker> walkers = new HashMap<>();
        final List<Integer> order = new ArrayList<>();
        final List<Hook> hooks = new ArrayList<>();
        final List<Bomb> bombs = new ArrayList<>();
        int tick;
        int moves;

        Walker add(int team, int x, int y) {
            Walker walker = new Walker(order.size() + 1, team, x, y);
            walkers.put(walker.id, walker);
            order.add(walker.id);
            place(walker, x, y);
            return walker;
        }

        private Walker living(int id) {
            Walker walker = walkers.get(id);
            return walker == null || walker.health <= 0 ? null : walker;
        }

        @Override
        public Walker walker(int id) {
            return living(id);
        }

        @Override
        public int side(Walker walker) {
            return walker.team;
        }

        @Override
        public void pulled(Walker walker, int by) {
            place(walker, walker.x, walker.y - by);
        }

        boolean wetAt(int col, int row) {
            return grid.water(col, row);
        }

        /** The nearest dry place within the grid. */
        static int dry(int width, int height, int x, int y, WaterTest water) {
            int col = Math.min(Math.max(x / CELL, 0), width - 1);
            int row = Math.min(Math.max(y / CELL, 0), height - 1);
            for (int off = 0; off < width; off++) {
                if (col - off >= 0 && !water.wet(col - off, row)) {
                    return row * width + col - off;
                }
                if (col + off < width && !water.wet(col + off, row)) {
                    return row * width + col + off;
                }
            }
            return row * width + col;
        }

        void place(Walker walker, int x, int y) {
            int cell = dry(grid.width(), grid.height(), x, y, this::wetAt);
            settle(walker, cell, tick);
        }

        void settle(Walker walker, int cell, int now) {
            walker.x = cell % grid.width() * CELL + CELL / 2;
            walker.y = cell / grid.width() * CELL + CELL / 2;
            moves += now > 0 ? 1 : 0;
        }

        void step(Walker walker) {
            Walker target = walker.target;
            if (target != null && target.health > 0 && far(walker, target) > CELL) {
                int dx = Integer.signum(target.x - walker.x) * CELL;
                int dy = Integer.signum(target.y - walker.y) * CELL;
                int cell = dry(grid.width(), grid.height(), walker.x + dx, walker.y + dy, this::wetAt);
                settle(walker, cell, tick);
                target.chasedBy = walker;
            } else if (target != null) {
                hit(target, walker.team, tick);
            }
            if (walker.chasedBy != null && walker.chasedBy.health > 0 && far(walker, walker.chasedBy) < 2 * CELL) {
                hit(walker.chasedBy, walker.team, tick);
            }
        }

        void hit(Walker walker, int team, int now) {
            if (walker.team != team) {
                walker.health -= 1 + now % 3;
            }
        }

        static int far(Walker a, Walker b) {
            return Math.abs(a.x - b.x) + Math.abs(a.y - b.y);
        }

        void run(int ticks) {
            for (int i = 0; i < ticks; i++) {
                tick++;
                for (int id : order) {
                    Walker walker = living(id);
                    if (walker != null) {
                        step(walker);
                    }
                }
                hooks.removeIf(h -> !h.pull());
                if (tick % 4 == 0) {
                    int hurt = 0;
                    for (Bomb bomb : bombs) {
                        hurt += bomb.burst(tick / 4 % 2);
                    }
                    System.out.println("tick " + tick + ": bombs hurt " + hurt);
                }
            }
        }

        void show() {
            for (int id : order) {
                Walker w = walkers.get(id);
                System.out.println(id + " of " + w.team + " at " + w.x + "," + w.y + " health " + w.health
                        + (living(id) == null ? " gone" : ""));
            }
            System.out.println(moves + " moves in " + tick + " ticks");
        }
    }

    public static void main(String[] args) {
        Game game = new Game();
        Walker a = game.add(0, 15, 12);
        Walker b = game.add(1, 82, 104);
        Walker c = game.add(1, 33, 55);
        Walker d = game.add(0, 200, -4);
        a.target = b;
        b.target = a;
        c.target = d;
        d.target = c;
        game.hooks.add(new Hook(game, b.id, 3));
        game.hooks.add(new Hook(game, 9, 3));
        game.bombs.add(new Bomb(game, c.id));
        game.bombs.add(new Bomb(game, d.id));
        game.show();
        game.run(6);
        game.show();
        game.run(9);
        game.show();
    }
}
