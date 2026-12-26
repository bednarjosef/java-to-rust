import java.util.ArrayList;
import java.util.List;

/**
 * Towers throw hooks and drop bombs. A hook knows only its host, an object of an inner class that has
 * nothing but the tower around it, and asks that for all that it has to know of the tower.
 */
public class HooksAndTheirHosts {
    interface HookHost {
        int position();

        boolean ready(int since);

        void caught(Unit unit, int by);

        String name();
    }

    interface BombHost {
        int position();

        int strength(int level);

        void spent();
    }

    static final class Unit {
        final String name;
        int at;
        int health;

        Unit(String name, int at, int health) {
            this.name = name;
            this.at = at;
            this.health = health;
        }
    }

    static final class Hook {
        private final HookHost host;
        private final Unit unit;
        private int since;
        private boolean done;

        Hook(HookHost host, Unit unit) {
            this.host = host;
            this.unit = unit;
        }

        void step() {
            since++;
            if (!host.ready(since)) {
                return;
            }
            int way = Integer.signum(host.position() - unit.at);
            unit.at += 2 * way;
            if (Math.abs(unit.at - host.position()) <= 2) {
                host.caught(unit, 3);
                done = true;
                System.out.println("  " + host.name() + " caught " + unit.name);
            }
        }
    }

    static final class Bomb {
        private final BombHost host;
        private final int level;
        private int fuse = 3;

        Bomb(BombHost host, int level) {
            this.host = host;
            this.level = level;
        }

        boolean tick(List<Unit> units) {
            fuse--;
            if (fuse > 0) {
                return false;
            }
            for (Unit unit : units) {
                int far = Math.abs(unit.at - host.position());
                if (far < 6) {
                    unit.health -= Math.max(0, host.strength(level) - far);
                }
            }
            host.spent();
            return true;
        }
    }

    static class Tower {
        final String name;
        final int place;
        final List<Hook> hooks = new ArrayList<>();
        final List<Bomb> bombs = new ArrayList<>();
        int caught;
        int bombsLeft = 2;
        int tick;

        Tower(String name, int place) {
            this.name = name;
            this.place = place;
        }

        /** Where the tower is seen from the other side. */
        int position(boolean mirrored) {
            return mirrored ? -place : place;
        }

        boolean ready(int since) {
            return since % 2 == 0 || caught > 1;
        }

        void hurt(Unit unit, int by) {
            unit.health -= by + caught;
        }

        private final class Thrower implements HookHost {
            @Override
            public int position() {
                return Tower.this.position(false);
            }

            @Override
            public boolean ready(int since) {
                return Tower.this.ready(since + tick);
            }

            @Override
            public void caught(Unit unit, int by) {
                hurt(unit, by);
                caught++;
            }

            @Override
            public String name() {
                return name + "'s hook";
            }
        }

        void hook(Unit unit) {
            hooks.add(new Hook(new Thrower(), unit));
        }

        void bomb(int level) {
            if (bombsLeft == 0) {
                return;
            }
            bombs.add(new Bomb(new BombHost() {
                @Override
                public int position() {
                    return place + 1;
                }

                @Override
                public int strength(int level) {
                    return 4 + 2 * level + caught;
                }

                @Override
                public void spent() {
                    bombsLeft--;
                }
            }, level));
        }

        void step(List<Unit> units) {
            tick++;
            for (Hook hook : hooks) {
                hook.step();
            }
            hooks.removeIf(hook -> hook.done);
            for (int i = bombs.size() - 1; i >= 0; i--) {
                if (bombs.get(i).tick(units)) {
                    bombs.remove(i);
                }
            }
        }
    }

    public static void main(String[] args) {
        List<Tower> towers = List.of(new Tower("north", 20), new Tower("south", -15));
        List<Unit> units = new ArrayList<>();
        units.add(new Unit("knight", 3, 30));
        units.add(new Unit("archer", 11, 12));
        units.add(new Unit("giant", -9, 60));
        towers.get(0).hook(units.get(0));
        towers.get(0).hook(units.get(1));
        towers.get(1).hook(units.get(2));
        for (int round = 1; round <= 12; round++) {
            for (Tower tower : towers) {
                if (round % 3 == 0) {
                    tower.bomb(round / 3);
                }
                tower.step(units);
            }
            if (round == 6) {
                towers.get(1).hook(units.get(0));
            }
            StringBuilder line = new StringBuilder("round " + round + ":");
            for (Unit unit : units) {
                line.append(' ').append(unit.name).append(' ').append(unit.at).append('/').append(unit.health);
            }
            System.out.println(line);
        }
        for (Tower tower : towers) {
            System.out.println(tower.name + " caught " + tower.caught + ", bombs left " + tower.bombsLeft
                    + ", seen at " + tower.position(true));
        }
    }
}
