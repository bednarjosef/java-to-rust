import java.util.*;

/** A machine whose stages are said by constants, and what the classes themselves say. */
public class Stages {
    enum Mode { FAST, SLOW }

    static final Mode MODE = Mode.SLOW;
    static final int[] STEPS = steps(MODE);
    static final Map<String, Stage> KNOWN = new LinkedHashMap<>();
    static final Stage FIRST = register(new Wash("wash", 3));
    static final Stage LAST = register(new Dry("dry"));

    interface Stage {
        String name();

        int cost(int load);

        static Stage named(String name) {
            Stage s = KNOWN.get(name);
            return s == null ? FIRST : s;
        }
    }

    record Wash(String name, int factor) implements Stage {
        @Override
        public int cost(int load) { return load * factor; }
    }

    static final class Dry implements Stage {
        private final String name;

        Dry(String name) { this.name = name; }

        @Override
        public String name() { return name; }

        @Override
        public int cost(int load) { return load + STEPS.length; }
    }

    static Stage register(Stage s) {
        KNOWN.put(s.name(), s);
        return s;
    }

    static int[] steps(Mode mode) {
        return switch (mode) {
            case FAST -> new int[] {1};
            case SLOW -> new int[] {1, 2, 4};
        };
    }

    abstract static class Machine {
        abstract int limit();

        String title() { return getClass().getSimpleName() + " up to " + limit(); }

        boolean takes(int load) { return load <= limit(); }
    }

    static class Small extends Machine {
        @Override
        int limit() { return 4; }
    }

    static class Large extends Machine {
        @Override
        int limit() { return 40; }
    }

    static int total(List<Stage> stages, int load) {
        int sum = 0;
        for (Stage s : stages) {
            sum += s.cost(load);
            if (s == LAST) sum += 100;
        }
        return sum;
    }

    public static void main(String[] args) {
        System.out.println(KNOWN.keySet() + " " + STEPS.length);
        System.out.println(Stage.named("dry").name() + " " + Stage.named("press").name());
        System.out.println(total(List.of(FIRST, LAST, FIRST), 5));
        for (Machine m : List.of(new Small(), new Large())) System.out.println(m.title() + " " + m.takes(10));
    }
}
