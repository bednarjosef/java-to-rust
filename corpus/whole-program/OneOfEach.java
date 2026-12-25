import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** A game with one world, one register and one scorer, which all know each other. */
public class OneOfEach {
    static final class Game {
        final World world;
        final Register register;
        final int seed;
        int turns;

        Game(int width, int seed) {
            this.seed = seed;
            this.world = new World(width);
            this.register = new Register(world, "R");
            world.add(register.named("early"), 3, 4);
            world.setScorer(new Scorer(world, register));
            for (int i = 0; i < 4; i++) {
                world.add(register.named("a" + i), (i * seed) % width, 5 + i);
            }
        }

        boolean step() {
            turns++;
            world.tick();
            return world.living() > 1 && turns < 40;
        }
    }

    static final class World {
        private final int width;
        private final List<Animal> animals = new ArrayList<>();
        private final int[] food;
        private Scorer scorer;
        private int now;

        World(int width) {
            this.width = width;
            this.food = new int[width];
            for (int i = 0; i < width; i++) {
                food[i] = i % 3;
            }
        }

        void setScorer(Scorer scorer) {
            this.scorer = scorer;
        }

        void add(String name, int at, int strength) {
            Animal animal = new Animal(this, name, at, strength);
            if (scorer != null) {
                scorer.met(animal);
            }
            animals.add(animal);
        }

        int living() {
            int n = 0;
            for (Animal a : animals) {
                if (a.strength > 0) {
                    n++;
                }
            }
            return n;
        }

        Animal other(Animal than) {
            for (Animal a : animals) {
                if (a != than && a.at == than.at && a.strength > 0) {
                    return a;
                }
            }
            return null;
        }

        int eat(int at) {
            if (food[at] == 0) {
                food[at] = now % 4 == 0 ? 2 : 0;
                return -1;
            }
            food[at]--;
            return 1;
        }

        void tick() {
            now++;
            for (Animal a : animals) {
                if (a.strength > 0) {
                    a.act();
                }
            }
        }
    }

    static final class Animal {
        final World world;
        final String name;
        int at;
        int strength;

        Animal(World world, String name, int at, int strength) {
            this.world = world;
            this.name = name;
            this.at = at;
            this.strength = strength;
        }

        void act() {
            at = (at + strength) % world.width;
            strength += world.eat(at);
            Animal other = world.other(this);
            if (other != null) {
                fight(other);
            }
        }

        void fight(Animal other) {
            Animal loser = other.strength < strength ? other : this;
            loser.strength -= 2;
            world.scorer.fought(this, other, loser);
        }
    }

    static final class Register {
        private final World world;
        private final String prefix;
        private final Map<String, Integer> asked = new HashMap<>();
        private int count;

        Register(World world, String prefix) {
            this.world = world;
            this.prefix = prefix;
        }

        String named(String name) {
            count++;
            asked.merge(name.substring(0, 1), 1, Integer::sum);
            return prefix + count + "-" + name + "@" + world.animals.size();
        }
    }

    static final class Scorer {
        private final World world;
        private final Register register;
        private final Map<String, Integer> points = new HashMap<>();
        private final StringBuilder log = new StringBuilder();

        Scorer(World world, Register register) {
            this.world = world;
            this.register = register;
        }

        void met(Animal animal) {
            points.put(animal.name, 0);
        }

        void fought(Animal one, Animal two, Animal loser) {
            Animal winner = loser == one ? two : one;
            points.merge(winner.name, 1 + world.now / 10, Integer::sum);
            if (loser.strength <= 0) {
                log.append(register.named("x")).append(" ended ").append(loser.name).append('\n');
            }
        }

        int of(Animal animal) {
            return points.getOrDefault(animal.name, -1);
        }
    }

    public static void main(String[] args) {
        Game game = new Game(11, 3 + args.length);
        while (game.step()) {
            if (game.turns % 5 == 0) {
                System.out.println(game.turns + ": " + game.world.living() + " of " + game.world.animals.size());
            }
        }
        for (Animal a : game.world.animals) {
            System.out.println(a.name + " " + a.at + " " + a.strength + " " + game.world.scorer.of(a));
        }
        System.out.print(game.world.scorer.log);
        System.out.println(game.register.count + " " + game.register.asked.get("a") + " " + game.seed);
    }
}
