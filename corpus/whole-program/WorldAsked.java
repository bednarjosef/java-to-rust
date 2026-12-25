import java.util.ArrayList;
import java.util.List;

/** Creatures that know the one world they live in, and can be asked for it. */
public class WorldAsked {
  interface Place {
    World world();

    int depth();
  }

  static class World {
    private final List<Creature> creatures = new ArrayList<>();
    private final List<String> events = new ArrayList<>();
    private int tick;

    World() {
      tick = 1;
    }

    Creature add(Creature c) {
      creatures.add(c);
      events.add(tick + ": " + c.name() + " at " + c.x);
      return c;
    }

    void step() {
      tick++;
      for (Creature c : new ArrayList<>(creatures)) {
        c.step();
      }
      creatures.removeIf(c -> c.life <= 0);
    }

    int tick() {
      return tick;
    }
  }

  abstract static class Creature implements Place {
    protected final World world;
    int x;
    int life;

    Creature(World world, int x, int life) {
      this.world = world;
      this.x = x;
      this.life = life;
    }

    @Override
    public World world() {
      return world;
    }

    abstract String name();

    abstract void step();
  }

  static class Fish extends Creature {
    Fish(World world, int x) {
      super(world, x, 3);
    }

    @Override
    String name() {
      return "fish";
    }

    @Override
    public int depth() {
      return 5 + world.tick();
    }

    @Override
    void step() {
      x += 2;
      life--;
      if (life == 1) {
        world.add(new Fish(world, x + 1));
      }
    }
  }

  static class Bird extends Creature {
    private int eggs = 2;

    Bird(World world, int x) {
      super(world, x, 9);
    }

    @Override
    String name() {
      return "bird";
    }

    @Override
    public int depth() {
      return -x;
    }

    @Override
    void step() {
      x -= 1;
      if (eggs > 0 && world.tick() % 2 == 0) {
        eggs--;
        hatch(this);
      }
    }

    static void hatch(Creature by) {
      World world = by.world();
      Creature made = new Bird(world, by.x * 2);
      made.life = 2;
      world.add(made);
    }
  }

  /** A place that is no creature: twice as deep as the one it is under. */
  static class Cave implements Place {
    private final Place above;

    Cave(Place above) {
      this.above = above;
    }

    @Override
    public World world() {
      return above.world();
    }

    @Override
    public int depth() {
      return 2 * above.depth();
    }

    Creature settle(int x) {
      World home = above.world();
      Creature made = new Fish(home, x);
      return home.add(made);
    }
  }

  static Creature stocked(Place place, int x) {
    World world = place.world();
    return world.add(new Fish(world, x + place.depth()));
  }

  static int deepest(Place place) {
    int most = place.depth();
    for (Creature c : place.world().creatures) {
      most = Math.max(most, c.depth());
    }
    return most;
  }

  static class Game {
    private final World world = new World();
    private int score;

    void run(int steps) {
      Creature first = world.add(new Fish(world, 0));
      world.add(new Bird(world, 10));
      for (int i = 0; i < steps; i++) {
        world.step();
        score += deepest(first) * world.creatures.size();
      }
      Cave cave = new Cave(first);
      score += deepest(cave);
      cave.settle(3);
      stocked(cave, 1);
      stocked(first, 2);
    }
  }

  public static void main(String[] args) {
    Game game = new Game();
    game.run(4 + args.length);
    for (String e : game.world.events) {
      System.out.println(e);
    }
    System.out.println(game.score + " " + game.world.creatures.size());
  }
}
