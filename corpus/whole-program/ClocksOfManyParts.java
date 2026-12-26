/**
 * Parts of a machine that each declare the length of a tick for themselves, as classes do that were
 * written at different times, next to numbers that are only the same by chance.
 */
public class ClocksOfManyParts {
    static final class Pump {
        private static final int TICK_MS = 50;
        private static final int WAITING = 1;
        private static final int RUNNING = 2;
        private static final String UNIT = "ms";
        private int state = WAITING;
        private int left;

        void start(int ms) {
            state = RUNNING;
            left = ms;
        }

        String step() {
            if (state == RUNNING) {
                left -= TICK_MS;
                if (left <= 0) {
                    state = WAITING;
                }
            }
            return state + ":" + left + UNIT;
        }
    }

    static final class Lamp {
        private static final int TICK_MS = 50;
        private static final int OFF = 1;
        private static final int WAITING = 3;
        private static final String UNIT = "ms";
        private int state = OFF;
        private int age;

        String step(boolean on) {
            age += TICK_MS;
            if (on) {
                state = WAITING;
            } else if (age > 4 * TICK_MS) {
                state = OFF;
            }
            return state + ":" + age + UNIT;
        }
    }

    static final class Gate {
        private static final int TICK_MS = 50;
        private static final int WAITING = 1;
        private static final int SPEED = 12;
        private int place;
        private int state = WAITING;

        int step() {
            place += SPEED * TICK_MS / 100;
            if (place > 20) {
                state++;
                place = 0;
            }
            return place * 10 + state;
        }
    }

    static final class Horn {
        private static final int TICK_MS = 100;
        private static final int SPEED = 12;
        private int waited;

        boolean step() {
            waited += TICK_MS;
            return waited % (SPEED * 25) == 0;
        }
    }

    public static void main(String[] args) {
        Pump pump = new Pump();
        Lamp lamp = new Lamp();
        Gate gate = new Gate();
        Horn horn = new Horn();
        pump.start(170);
        for (int i = 0; i < 7; i++) {
            System.out.println(pump.step() + " " + lamp.step(i % 3 == 0) + " " + gate.step() + " " + horn.step());
        }
    }
}
