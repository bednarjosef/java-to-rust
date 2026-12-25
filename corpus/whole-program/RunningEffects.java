import java.util.ArrayList;
import java.util.List;

// Effects of several kinds run on units and change themselves, the unit they run on, and the others
// of its battle, which run effects of their own: what each kind counts is only its own.
public class RunningEffects {
    static abstract class Effect {
        final Unit on;
        boolean finished;
        int runs;

        Effect(Unit on) {
            this.on = on;
        }

        abstract void tick(int ms);

        void stop() {
            finished = true;
            on.battle.note(on.name + " is rid of " + name());
        }

        String name() {
            return "an effect";
        }

        boolean stacks(Effect other) {
            return false;
        }
    }

    static final class Poison extends Effect {
        private int left;
        private int sinceLast;
        private final int damage;

        Poison(Unit on, int left, int damage) {
            super(on);
            this.left = left;
            this.damage = damage;
        }

        @Override
        void tick(int ms) {
            left -= ms;
            sinceLast += ms;
            while (sinceLast >= 100) {
                sinceLast -= 100;
                on.hurt(damage);
                runs++;
            }
            if (left <= 0) {
                stop();
            }
        }

        @Override
        String name() {
            return "poison after " + runs + " times";
        }
    }

    static final class Shield extends Effect {
        private int strength;

        Shield(Unit on, int strength) {
            super(on);
            this.strength = strength;
        }

        int absorb(int damage) {
            int taken = Math.min(damage, strength);
            strength -= taken;
            if (strength == 0 && !finished) {
                stop();
            }
            return damage - taken;
        }

        @Override
        void tick(int ms) {
            runs++;
        }

        @Override
        String name() {
            return "a shield";
        }

        @Override
        boolean stacks(Effect other) {
            return other instanceof Shield s && s.strength + strength < 100;
        }
    }

    static final class Rage extends Effect {
        private int charge;
        private boolean raging;

        Rage(Unit on) {
            super(on);
        }

        @Override
        void tick(int ms) {
            charge += on.hits;
            on.hits = 0;
            if (!raging && charge >= 3) {
                raging = true;
                on.battle.note(on.name + " rages");
                for (Unit u : on.battle.units) {
                    if (u != on) {
                        u.hurt(charge);
                        charge--;
                    }
                }
            }
            if (raging && charge <= 0) {
                raging = false;
                stop();
            }
        }

        @Override
        String name() {
            return "rage";
        }
    }

    static final class Unit {
        final Battle battle;
        final String name;
        final List<Effect> effects = new ArrayList<>();
        int health;
        int hits;

        Unit(Battle battle, String name, int health) {
            this.battle = battle;
            this.name = name;
            this.health = health;
        }

        void hurt(int damage) {
            hits++;
            for (Effect e : effects) {
                if (e instanceof Shield s && !s.finished) {
                    damage = s.absorb(damage);
                }
            }
            health -= damage;
            if (health <= 0 && health + damage > 0) {
                battle.note(name + " falls");
            }
        }

        boolean add(Effect effect) {
            for (Effect e : effects) {
                if (e.stacks(effect)) {
                    battle.note(name + " has enough");
                    return false;
                }
            }
            effects.add(effect);
            return true;
        }

        void tick(int ms) {
            for (int i = 0; i < effects.size(); i++) {
                Effect e = effects.get(i);
                if (!e.finished) {
                    e.tick(ms);
                }
            }
            effects.removeIf(e -> e.finished);
        }
    }

    static final class Battle {
        final List<Unit> units = new ArrayList<>();
        final List<String> notes = new ArrayList<>();
        int time;

        Unit unit(String name, int health) {
            Unit u = new Unit(this, name, health);
            units.add(u);
            return u;
        }

        void note(String what) {
            notes.add(time + ": " + what);
        }

        void tick(int ms) {
            time += ms;
            for (Unit u : units) {
                u.tick(ms);
            }
        }
    }

    public static void main(String[] args) {
        Battle battle = new Battle();
        Unit knight = battle.unit("Knight", 60);
        Unit witch = battle.unit("Witch", 25);
        Unit golem = battle.unit("Golem", 200);
        knight.add(new Poison(knight, 500, 9));
        knight.add(new Rage(knight));
        witch.add(new Shield(witch, 5));
        witch.add(new Poison(witch, 300, 4));
        witch.add(new Shield(witch, 90));
        golem.add(new Shield(golem, 40));
        System.out.println(golem.add(new Shield(golem, 10)));
        golem.add(new Rage(golem));
        for (int i = 0; i < 12; i++) {
            battle.tick(50);
            if (i == 6) {
                golem.hurt(45);
                golem.hurt(1);
                golem.hurt(1);
            }
        }
        for (String note : battle.notes) {
            System.out.println(note);
        }
        for (Unit u : battle.units) {
            System.out.println(u.name + ": " + u.health + ", " + u.effects.size() + " effects");
        }
    }
}
