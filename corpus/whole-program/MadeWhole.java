import java.util.ArrayList;
import java.util.List;
import java.util.function.IntSupplier;

/** Constructors that hand the object on before they have given it all of its fields. */
public class MadeWhole {
    static final class Yard {
        final List<Crane> cranes = new ArrayList<>();
        final StringBuilder log = new StringBuilder();
        int made;

        void register(Crane c) {
            cranes.add(c);
            log.append(c.name).append(' ');
        }

        int next() {
            return made++;
        }
    }

    static final class Motor {
        final int power;
        private int turns;

        Motor(int power) {
            this.power = power;
        }

        void turn(int times) {
            turns += times * power;
        }

        int turns() {
            return turns;
        }
    }

    static final class Rope {
        private final Motor motor;
        private final int length;

        Rope(Motor motor, int length) {
            this.motor = motor;
            this.length = length;
        }

        int left() {
            return length - motor.turns();
        }
    }

    static final class Gauge {
        private final Crane crane;

        Gauge(Crane crane) {
            this.crane = crane;
        }

        String shown() {
            return crane.name + ":" + crane.rope.left() + (crane.partner == null ? "" : "+" + crane.partner.name);
        }
    }

    static final class Crane {
        final String name;
        private final Gauge gauge = new Gauge(this);
        private final IntSupplier load;
        private final Motor motor;
        private final Rope rope;
        private final List<String> done = new ArrayList<>();
        private final int number;
        private Crane partner;

        Crane(Yard yard, String name, int power, int length) {
            this.name = name;
            yard.register(this);
            load = () -> number() + motor().power;
            if (power < 1) {
                throw new IllegalArgumentException("a crane without power: " + name);
            }
            int tail = length / 2;
            this.motor = new Motor(power);
            this.rope = new Rope(motor, length + tail);
            // Whoever is registered counts already.
            this.number = yard.cranes.size() * 10 + yard.next();
        }

        Motor motor() {
            return motor;
        }

        int number() {
            return number;
        }

        void lift(int times) {
            motor.turn(times);
            done.add(times + "/" + load.getAsInt());
            if (partner != null && rope.left() < 0) {
                partner.lift(1);
            }
        }
    }

    static final class Tag {
        private final Nest of;
        private final String text;
        private int asked;

        Tag(Nest of, String text) {
            this.of = of;
            this.text = text;
        }

        String shown() {
            asked++;
            return text + of.depth + (of.inner == null ? "." : ">" + of.inner.tag.shown()) + asked;
        }
    }

    /** Makes another one of its kind before it is there itself. */
    static final class Nest {
        private final Tag tag;
        private final int depth;
        private final Nest inner;
        private final List<Tag> tags = new ArrayList<>();

        Nest(int depth) {
            this.tag = new Tag(this, depth % 2 == 0 ? "even" : "odd");
            this.depth = depth;
            this.inner = depth > 0 ? new Nest(depth - 1) : null;
            tags.add(tag);
            if (inner != null) {
                tags.addAll(inner.tags);
            }
        }
    }

    /** Asks its part for something before all of its fields are there. */
    static final class Scale {
        private final Tray left;
        private final int most;
        private final int start;

        Scale(int most) {
            this.left = new Tray(this, 3);
            this.most = most;
            this.start = left.room();
        }
    }

    static final class Tray {
        private final Scale of;
        private int used;

        Tray(Scale of, int used) {
            this.of = of;
            this.used = used;
        }

        int room() {
            return of.most - used++;
        }
    }

    public static void main(String[] args) {
        Yard yard = new Yard();
        Crane first = new Crane(yard, "first", 2, 10);
        Crane second = new Crane(yard, "second", 3, 21);
        first.partner = second;
        for (int i = 1; i < 5; i++) {
            for (Crane c : yard.cranes) {
                c.lift(i);
                System.out.println(c.gauge.shown() + " " + c.done);
            }
        }
        try {
            yard.cranes.get(0).partner = new Crane(yard, "third", 0, 1);
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        System.out.println(yard.log + "" + yard.cranes.size() + " " + yard.made);
        Nest nest = new Nest(3);
        for (Tag tag : nest.tags) {
            System.out.println(tag.shown());
        }
        Scale scale = new Scale(20);
        System.out.println(scale.start + " " + scale.left.room() + " " + scale.left.room());
    }
}
