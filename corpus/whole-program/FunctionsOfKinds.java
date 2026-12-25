import java.util.*;
import java.util.function.*;
public class FunctionsOfKinds {
    interface Binding { Supplier<Integer> speed(); IntUnaryOperator scaled(int by); String label(); }
    static final class Fixed implements Binding {
        final int value; final String name;
        Fixed(int value, String name) { this.value = value; this.name = name; }
        public Supplier<Integer> speed() { return () -> value; }
        public IntUnaryOperator scaled(int by) { return n -> n * value + by + name.length(); }
        public String label() { return name; }
    }
    static final class Owned implements Binding {
        final Unit owner; final List<Integer> steps;
        Owned(Unit owner, List<Integer> steps) { this.owner = owner; this.steps = steps; }
        public Supplier<Integer> speed() { return () -> owner == null ? steps.size() : owner.speed + steps.get(0); }
        public IntUnaryOperator scaled(int by) { return n -> n + steps.size() * by; }
        public String label() { return "owned"; }
    }
    static final class Unit { int speed; Unit(int speed) { this.speed = speed; } }
    public static void main(String[] args) {
        Unit u = new Unit(4 + args.length);
        List<Binding> all = new ArrayList<>();
        all.add(new Fixed(3, "three"));
        all.add(new Owned(u, List.of(7, 8)));
        all.add(new Owned(null, List.of(1)));
        List<Supplier<Integer>> speeds = new ArrayList<>();
        for (Binding b : all) speeds.add(b.speed());
        u.speed = 50;
        for (Supplier<Integer> s : speeds) System.out.println(s.get());
        for (Binding b : all) System.out.println(b.label() + " " + b.scaled(5).applyAsInt(10));
    }
}
