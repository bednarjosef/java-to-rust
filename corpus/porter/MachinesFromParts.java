import java.util.*;

// A builder that hands on objects, not only lists: each has one holder at a time, though all of them
// change after that.
public class MachinesFromParts {
    interface Alarm {
        String rings(int hours);
    }

    static class Bell implements Alarm {
        private int times;

        public String rings(int hours) {
            times++;
            return "ding " + times + " at " + hours;
        }
    }

    static class Lamp implements Alarm {
        public String rings(int hours) {
            return "light at " + hours;
        }
    }

    static class Engine {
        private final String name;
        private int hours;

        Engine(String name) {
            this.name = name;
        }

        void run(int more) {
            hours += more;
        }

        int hours() {
            return hours;
        }

        String name() {
            return name;
        }
    }

    static class Log {
        private final List<String> lines = new ArrayList<>();

        void say(String line) {
            lines.add(line);
        }

        int size() {
            return lines.size();
        }
    }

    static class Machine {
        private final Engine engine;
        private final Log log;
        private final Alarm alarm;
        private final int wheels;

        Machine(Engine engine, Log log, Alarm alarm, int wheels) {
            this.engine = engine;
            this.log = log;
            this.alarm = alarm;
            this.wheels = wheels;
        }

        void work(int hours) {
            engine.run(hours);
            log.say("worked " + hours);
            if (engine.hours() > 10) {
                log.say(alarm.rings(engine.hours()));
            }
        }

        void report() {
            System.out.println(engine.name() + " on " + wheels + " wheels, " + engine.hours() + " hours");
            for (String line : log.lines) {
                System.out.println("  " + line);
            }
        }
    }

    static class Builder {
        private Engine engine = new Engine("small");
        private final Log log = new Log();
        private Alarm alarm = new Bell();
        private int wheels = 4;

        Builder engine(String name) {
            engine = new Engine(name);
            return this;
        }

        Builder silent() {
            alarm = new Lamp();
            return this;
        }

        Builder wheels(int count) {
            wheels = count;
            log.say("has " + count + " wheels");
            return this;
        }

        Machine build() {
            log.say("built with " + engine.name() + " after " + log.size() + " notes");
            return new Machine(engine, log, alarm, wheels);
        }
    }

    public static void main(String[] args) {
        Machine digger = new Builder().engine("strong").wheels(6).build();
        Machine cart = new Builder().silent().build();
        for (int day = 1; day <= 4; day++) {
            digger.work(day * 2);
            cart.work(day + 3);
        }
        digger.report();
        cart.report();
    }
}
