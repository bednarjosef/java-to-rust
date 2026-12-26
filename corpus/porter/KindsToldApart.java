import java.util.ArrayList;
import java.util.List;

/**
 * Orders of several kinds that are told apart by which one they are, beside a list of parts whose
 * kinds are each used on their own.
 */
public class KindsToldApart {
  abstract static class Order {
    private final String name;
    private final int delay;

    Order(String name, int delay) {
      this.name = name;
      this.delay = delay;
    }

    String name() {
      return name;
    }

    int delay() {
      return delay;
    }

    abstract Run start(Shop shop);
  }

  static final class Wait extends Order {
    private final int minutes;

    Wait(String name, int minutes) {
      super(name, 0);
      this.minutes = minutes;
    }

    @Override
    Run start(Shop shop) {
      return new WaitRun(this);
    }
  }

  static final class Repeat extends Order {
    private final int times;
    private final Order part;

    Repeat(String name, int delay, int times, Order part) {
      super(name, delay);
      this.times = times;
      this.part = part;
    }

    @Override
    Run start(Shop shop) {
      return new RepeatRun(this);
    }
  }

  static final class Tell extends Order {
    private final String text;

    Tell(String name, String text) {
      super(name, 1);
      this.text = text;
    }

    @Override
    Run start(Shop shop) {
      shop.log.add(name() + " says " + text);
      return null;
    }
  }

  interface Run {
    boolean step(Shop shop);

    Order order();
  }

  static final class WaitRun implements Run {
    private final Wait order;
    private int waited;

    WaitRun(Wait order) {
      this.order = order;
    }

    @Override
    public boolean step(Shop shop) {
      waited++;
      return waited >= order.minutes + order.delay();
    }

    @Override
    public Order order() {
      return order;
    }
  }

  static final class RepeatRun implements Run {
    private final Repeat order;
    private int done;

    RepeatRun(Repeat order) {
      this.order = order;
    }

    @Override
    public boolean step(Shop shop) {
      done++;
      shop.begin(order.part);
      shop.log.add(order.name() + " " + done + " of " + order.times);
      return done >= order.times;
    }

    @Override
    public Order order() {
      return order;
    }
  }

  interface Part {
    int price();
  }

  static final class Wheel implements Part {
    private final int spokes;
    private final int size;

    Wheel(int spokes, int size) {
      this.spokes = spokes;
      this.size = size;
    }

    @Override
    public int price() {
      return spokes * 2 + size;
    }
  }

  static final class Bell implements Part {
    private final String sound;

    Bell(String sound) {
      this.sound = sound;
    }

    @Override
    public int price() {
      return sound.length();
    }
  }

  static final class Shop {
    private final List<Run> runs = new ArrayList<>();
    private final List<String> log = new ArrayList<>();

    void begin(Order order) {
      Run run = order.start(this);
      if (run != null) {
        runs.add(run);
      }
    }

    boolean busy(Order order) {
      for (Run run : runs) {
        if (run.order() == order) {
          return true;
        }
      }
      return false;
    }

    void step() {
      for (int i = runs.size() - 1; i >= 0; i--) {
        if (runs.get(i).step(this)) {
          runs.remove(i);
        }
      }
    }
  }

  static Wheel larger(Wheel one, Wheel other) {
    return one.size >= other.size ? one : other;
  }

  public static void main(String[] args) {
    Shop shop = new Shop();
    Order tell = new Tell("bell", "ding");
    Order pause = new Wait("pause", 3);
    Order same = new Wait("pause", 3);
    Order bells = new Repeat("bells", 3, 2, tell);
    shop.begin(pause);
    shop.begin(bells);
    for (int i = 0; i < 4; i++) {
      System.out.println(shop.busy(pause) + " " + shop.busy(same) + " " + shop.busy(bells));
      shop.step();
    }
    shop.log.forEach(System.out::println);

    Wheel[] wheels = {new Wheel(28, 20), new Wheel(32, 26), new Wheel(36, 24)};
    Wheel largest = wheels[0];
    List<Part> parts = new ArrayList<>();
    for (Wheel wheel : wheels) {
      largest = larger(largest, wheel);
      parts.add(wheel);
    }
    parts.add(new Bell("ring"));
    parts.add(largest);
    int all = 0;
    for (Part part : parts) {
      all += part.price();
    }
    System.out.println(all + " with " + largest.spokes + " spokes");
  }
}
