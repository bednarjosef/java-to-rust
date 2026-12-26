import java.util.ArrayList;
import java.util.List;

/**
 * Orders of several kinds, each with what all orders have from the class above them. What carries an
 * order out keeps the order itself, whose kind it knows.
 */
public class KindsWithTheirRuns {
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

    String shown() {
      return name() + " after " + delay;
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
    private final int every;
    private final Order part;

    Repeat(String name, int delay, int times, int every, Order part) {
      super(name, delay);
      this.times = times;
      this.every = every;
      this.part = part;
    }

    @Override
    Run start(Shop shop) {
      shop.log.add("repeats " + part.name());
      return new RepeatRun(this);
    }

    int whole() {
      return times * every;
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
      shop.log.add(text);
      return null;
    }
  }

  static final class Pay extends Order {
    private final int amount;
    private final int limit;

    Pay(String name, int amount, int limit) {
      super(name, 2);
      this.amount = amount;
      this.limit = limit;
    }

    @Override
    Run start(Shop shop) {
      return new PayRun(this, shop.paid);
    }
  }

  interface Run {
    boolean step(Shop shop);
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
      return waited >= order.minutes;
    }
  }

  static final class RepeatRun implements Run {
    private final Repeat order;
    private int done;
    private int clock;

    RepeatRun(Repeat order) {
      this.order = order;
      this.clock = order.every;
    }

    @Override
    public boolean step(Shop shop) {
      clock--;
      if (clock > 0) {
        return false;
      }
      clock = order.every;
      done++;
      shop.begin(order.part);
      shop.log.add(order.name() + " " + done + " of " + order.times + ", " + order.whole());
      return done >= order.times;
    }
  }

  static final class PayRun implements Run {
    private final Pay order;
    private final int before;

    PayRun(Pay order, int before) {
      this.order = order;
      this.before = before;
    }

    @Override
    public boolean step(Shop shop) {
      if (shop.paid + order.amount > order.limit) {
        shop.log.add(order.name() + " stops at " + shop.paid + " from " + before);
        return true;
      }
      shop.paid += order.amount;
      return shop.paid - before >= 3 * order.amount;
    }
  }

  static final class Shop {
    private final List<Run> runs = new ArrayList<>();
    private final List<String> log = new ArrayList<>();
    private int paid;

    void begin(Order order) {
      Run run = order.start(this);
      if (run != null) {
        runs.add(run);
      }
    }

    void step() {
      int count = runs.size();
      for (int i = count - 1; i >= 0; i--) {
        if (runs.get(i).step(this)) {
          runs.remove(i);
        }
      }
    }
  }

  static Repeat twice(Repeat order) {
    return new Repeat(order.name() + " twice", 0, 2 * order.times, order.every, order.part);
  }

  public static void main(String[] args) {
    Shop shop = new Shop();
    Order tell = new Tell("bell", "ding");
    Repeat bells = new Repeat("bells", 3, 2, 2, tell);
    List<Order> orders = new ArrayList<>();
    orders.add(new Wait("pause", 3));
    orders.add(bells);
    orders.add(twice(bells));
    orders.add(new Pay("rent", 40, 100));
    orders.add(new Pay("fee", 5, 200));
    for (Order order : orders) {
      System.out.println(order.shown());
      shop.begin(order);
    }
    for (int i = 0; i < 9; i++) {
      shop.step();
      System.out.println(i + ": " + shop.runs.size() + " runs, paid " + shop.paid);
    }
    shop.log.forEach(System.out::println);
  }
}
