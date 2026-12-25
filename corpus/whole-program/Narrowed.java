import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Lists that others narrow, look-ups whose key is read with a count, and a part lent beside its whole. */
public class Narrowed {
  record Candidate(String name, int distance, int health) {}

  static final class Config {
    int range;
    int speed;
    final List<Integer> steps = new ArrayList<>();

    Config(int range, int speed) {
      this.range = range;
      this.speed = speed;
    }
  }

  static final class Chain {
    Config config;
    int moved;
    final List<String> marks = new ArrayList<>();

    Chain(Config config) {
      this.config = config;
    }

    void record(String mark) {
      marks.add(mark);
      moved += 1;
    }

    void restart(int by) {
      config.steps.add(by);
      reset(config, this, by);
    }
  }

  static void reset(Config config, Chain chain, int by) {
    if (config.range > by) {
      chain.record("far");
      return;
    }
    chain.record("near " + config.speed);
    chain.moved += config.range + config.steps.size();
  }

  /** Counts what is read of it. */
  static final class Row {
    final Map<String, String> cells = new HashMap<>();
    int reads;

    String text(String column) {
      reads++;
      return cells.get(column);
    }
  }

  static List<Candidate> ties(String strategy, List<Candidate> pool) {
    int best = Integer.MAX_VALUE;
    for (Candidate c : pool) {
      best = Math.min(best, key(strategy, c));
    }
    List<Candidate> ties = new ArrayList<>();
    for (Candidate c : pool) {
      if (key(strategy, c) == best && best < 100) {
        ties.add(c);
      }
    }
    return ties;
  }

  static int key(String strategy, Candidate c) {
    return switch (strategy) {
      case "near" -> c.distance();
      case "weak" -> c.health();
      default -> 1000;
    };
  }

  static Candidate pick(List<Candidate> pool, List<String> strategies) {
    if (pool.isEmpty()) {
      return null;
    }
    for (String strategy : strategies) {
      List<Candidate> ties = ties(strategy, pool);
      if (!ties.isEmpty()) {
        pool = ties;
        if (pool.size() == 1) {
          break;
        }
      }
    }
    return pool.get(0);
  }

  static List<Candidate> ranked(List<Candidate> pool, List<String> strategies, int cap) {
    List<Candidate> out = new ArrayList<>();
    List<Candidate> left = new ArrayList<>(pool);
    int k = 0;
    while (out.size() < cap && !left.isEmpty()) {
      if (k == strategies.size()) {
        out.add(left.remove(0));
        k = 0;
        continue;
      }
      List<Candidate> ties = ties(strategies.get(k), left);
      if (ties.isEmpty()) {
        k++;
        continue;
      }
      if (out.size() + ties.size() <= cap) {
        out.addAll(ties);
        left.removeAll(ties);
        k = 0;
      } else {
        left = ties;
        k++;
      }
    }
    return out;
  }

  public static void main(String[] args) {
    List<Candidate> all = new ArrayList<>();
    all.add(new Candidate("knight", 3, 90));
    all.add(new Candidate("archer", 5, 40));
    all.add(new Candidate("goblin", 3, 40));
    all.add(new Candidate("giant", 9, 99));
    all.add(new Candidate("bat", 5, 20));
    for (List<String> strategies : List.of(List.of("near", "weak"), List.of("weak"), List.of("none", "near"))) {
      System.out.println(strategies + " " + pick(all, strategies));
      for (Candidate c : ranked(all, strategies, 3)) {
        System.out.println("  " + c.name());
      }
    }
    System.out.println(pick(new ArrayList<>(), List.of("near")) == null);

    Chain chain = new Chain(new Config(4, 60));
    chain.restart(2);
    chain.restart(7);
    chain.restart(4);
    System.out.println(chain.moved + " " + chain.marks);

    Map<String, Integer> forms = new HashMap<>();
    forms.put("ground", 1);
    forms.put("air", 2);
    Row row = new Row();
    row.cells.put("Form", "air");
    row.cells.put("Other", "ground");
    Integer form = forms.get(row.text("Form"));
    if (form == null) {
      throw new IllegalStateException("no form");
    }
    System.out.println(form + " " + forms.containsKey(row.text("Other")) + " " + row.reads);
  }
}
