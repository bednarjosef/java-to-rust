import java.util.ArrayList;
import java.util.List;

/** A method that several interfaces have a version of: the one that says it last counts. */
public class NearestDefault {
    interface Greeter {
        String name();

        default String greet() {
            return "hi " + name() + end();
        }

        default String end() {
            return ".";
        }
    }

    interface Loud extends Greeter {
        @Override
        default String greet() {
            return Greeter.super.greet().toUpperCase();
        }

        @Override
        default String end() {
            return "!";
        }
    }

    static class Person implements Greeter {
        private final String name;

        Person(String name) {
            this.name = name;
        }

        @Override
        public String name() {
            return name;
        }
    }

    /** Has the methods of `Greeter` by way of its superclass, and those of `Loud` in their place. */
    static class Crier extends Person implements Loud {
        Crier(String name) {
            super(name);
        }
    }

    static class Clerk extends Person {
        Clerk(String name) {
            super(name);
        }

        @Override
        public String end() {
            return ", next please.";
        }
    }

    /** What a superclass says itself goes before what any interface says. */
    static class Usher extends Clerk implements Loud {
        Usher(String name) {
            super(name);
        }
    }

    static class Parrot extends Crier {
        private int times;

        Parrot(String name) {
            super(name);
        }

        @Override
        public String greet() {
            times++;
            return super.greet() + times;
        }
    }

    public static void main(String[] args) {
        List<Greeter> all = new ArrayList<>();
        all.add(new Person("ann"));
        all.add(new Crier("bob"));
        all.add(new Clerk("cy"));
        all.add(new Usher("dee"));
        all.add(new Parrot("eve"));
        for (int i = 0; i < 2; i++) {
            for (Greeter g : all) {
                System.out.println(g.name() + ": " + g.greet());
            }
        }
        Crier crier = new Crier("flo");
        System.out.println(crier.greet() + crier.end());
    }
}
