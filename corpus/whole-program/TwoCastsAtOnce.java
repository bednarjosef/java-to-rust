import java.util.ArrayList;
import java.util.List;

/** A method that takes two objects for ones of their own classes, and needs both of them to its end. */
public class TwoCastsAtOnce {
    static abstract class Action {
        final String name;

        Action(String name) {
            this.name = name;
        }
    }

    static final class Strike extends Action {
        final List<Integer> damages;
        final int percent;

        Strike(List<Integer> damages, int percent) {
            super("strike");
            this.damages = damages;
            this.percent = percent;
        }
    }

    static final class Pause extends Action {
        final int ticks;

        Pause(int ticks) {
            super("pause");
            this.ticks = ticks;
        }
    }

    static abstract class Thing {
        final int id;
        int hits;

        Thing(int id) {
            this.id = id;
        }
    }

    static final class Field extends Thing {
        final int level;
        final String rarity;

        Field(int id, int level, String rarity) {
            super(id);
            this.level = level;
            this.rarity = rarity;
        }
    }

    static final class Walker extends Thing {
        Walker(int id) {
            super(id);
        }
    }

    static final class Holder {
        final Thing owner;
        final List<Run> runs = new ArrayList<>();

        Holder(Thing owner) {
            this.owner = owner;
        }
    }

    static abstract class Run {
        final Action action;

        Run(Action action) {
            this.action = action;
        }

        abstract int step(Holder holder, int index);
    }

    static final class StrikeRun extends Run {
        private final Strike strike;
        private int most;

        StrikeRun(Strike strike) {
            super(strike);
            this.strike = strike;
        }

        private int amount(Holder holder, int index) {
            Field field = (Field) holder.owner;
            Strike columns = strike;
            int scaled = columns.damages.get(index) * (100 + field.level * 10) / 100 + field.rarity.length();
            if (field.id > 2 && columns.percent >= 1) {
                scaled = scaled * columns.percent / 100;
            }
            return scaled;
        }

        @Override
        int step(Holder holder, int index) {
            int amount = amount(holder, index);
            if (amount > most) {
                most = amount;
                holder.owner.hits++;
            }
            return amount(holder, 0) + most;
        }
    }

    static final class PauseRun extends Run {
        private int left;

        PauseRun(Pause pause) {
            super(pause);
            left = pause.ticks;
        }

        @Override
        int step(Holder holder, int index) {
            left -= index;
            return left;
        }
    }

    public static void main(String[] args) {
        List<Holder> holders = new ArrayList<>();
        holders.add(new Holder(new Field(1, 3, "rare")));
        holders.add(new Holder(new Field(5, 4, "common")));
        holders.add(new Holder(new Walker(9)));
        Strike strike = new Strike(List.of(10, 20, 30), 50);
        holders.get(0).runs.add(new StrikeRun(strike));
        holders.get(1).runs.add(new StrikeRun(strike));
        holders.get(1).runs.add(new PauseRun(new Pause(70)));
        holders.get(2).runs.add(new PauseRun(new Pause(7)));
        for (int i = 0; i < 3; i++) {
            for (Holder holder : holders) {
                for (Run run : holder.runs) {
                    int step = run.step(holder, i);
                    System.out.println(run.action.name + " " + step + " " + holder.owner.hits);
                }
            }
        }
    }
}
