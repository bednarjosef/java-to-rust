import java.util.ArrayList;
import java.util.List;

/**
 * What a link has is shared by all that are hit through it, or there is no link: a choice whose
 * sides are made there. And a loop over a list that nobody fills.
 */
public class SharedChain {
  static final class Link {
    private final int x;
    private final int y;
    private final int radius;
    private final List<Integer> hits;

    Link(int x, int y, int radius, List<Integer> hits) {
      this.x = x;
      this.y = y;
      this.radius = radius;
      this.hits = hits;
    }

    List<Integer> getHits() {
      return hits;
    }
  }

  record Shared(int x, int y, int radius, List<Integer> hits) {}

  static final class Shot {
    private Link chain;
    private int deflections;
    private int at;

    Link getChain() {
      return chain;
    }

    int getDeflections() {
      return deflections;
    }
  }

  interface Questions {
    boolean hidden(int victim);

    int damage(int victim, int dealt);
  }

  static int hit(List<Integer> victims, Shared shared, Questions questions) {
    int sum = 0;
    for (int victim : victims) {
      if (questions.hidden(victim)) {
        continue;
      }
      if (shared != null) {
        int far = Math.abs(victim - shared.x() - shared.y());
        if (shared.radius() > 0 && far > shared.radius()) {
          continue;
        }
        if (shared.hits().contains(victim)) {
          continue;
        }
        shared.hits().add(victim);
      }
      sum += questions.damage(victim, 3);
    }
    return sum;
  }

  static List<Integer> bystanders() {
    return new ArrayList<>();
  }

  static int impact(Shot shot, List<Integer> all) {
    List<Integer> victims = new ArrayList<>();
    for (int a : all) {
      victims.add(a + shot.at);
    }
    Link chain = shot.getChain();
    Shared shared =
        chain == null
            ? null
            : shot.getDeflections() != 0
                ? new Shared(0, 0, 0, chain.getHits())
                : new Shared(chain.x, chain.y, chain.radius, chain.getHits());
    int sum =
        hit(
            victims,
            shared,
            new Questions() {
              @Override
              public boolean hidden(int victim) {
                return victim == shot.at;
              }

              @Override
              public int damage(int victim, int dealt) {
                return victim * dealt + shot.getDeflections();
              }
            });
    List<Integer> found = bystanders();
    for (int other : found) {
      int far = other - shot.at;
      if (far == 2 || all.contains(other)) {
        continue;
      }
      all.add(other);
      sum += far;
    }
    return sum;
  }

  public static void main(String[] args) {
    List<Integer> all = new ArrayList<>(List.of(0, 1, 2, 3, 4, 9, 14));
    Link near = new Link(3, 1, 5, new ArrayList<>(List.of(4)));
    Link far = new Link(8, 2, 6, new ArrayList<>());
    for (int i = 0; i < 6; i++) {
      Shot shot = new Shot();
      shot.at = i;
      if (i != 2) {
        shot.chain = i % 2 == 0 ? near : far;
      }
      shot.deflections = i / 3;
      System.out.println(impact(shot, all) + " " + near.hits + " " + far.hits);
    }
  }
}
