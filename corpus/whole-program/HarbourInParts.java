import java.util.ArrayList;
import java.util.List;

/** A harbour with a clock, tides, a crane yard and a ledger: one of each, and all of them know one another. */
public class HarbourInParts {
    static final class Clock {
        private final Harbour harbour;
        private int minute;
        private int hour;
        private int day = 1;
        private boolean night = true;
        private int ticks;

        Clock(Harbour harbour) {
            this.harbour = harbour;
        }

        void advance(int by) {
            minute += by;
            ticks++;
            while (minute >= 60) {
                minute -= 60;
                hour++;
            }
            if (hour >= 24) {
                hour -= 24;
                day++;
                harbour.ledger.close(day - 1);
            }
            night = hour < 6 || hour >= 22;
        }

        String text() {
            return day + "/" + (hour < 10 ? "0" : "") + hour + ":" + (minute < 10 ? "0" : "") + minute;
        }
    }

    static final class Tides {
        private final Clock clock;
        private int level;
        private boolean rising = true;
        private int highest;
        private int lowest;
        private int turns;

        Tides(Clock clock) {
            this.clock = clock;
        }

        void flow() {
            level += rising ? 3 : -2;
            highest = Math.max(highest, level);
            lowest = Math.min(lowest, level);
            if (level > 20 || level < -10) {
                rising = !rising;
                turns++;
                if (turns % 3 == 0) {
                    System.out.println("tide turns at " + clock.text() + ", level " + level);
                }
            }
        }

        boolean deepEnough(int draught) {
            return level + 10 >= draught;
        }
    }

    static final class Ship {
        final String name;
        final int draught;
        int cargo;
        boolean moored;

        Ship(String name, int draught, int cargo) {
            this.name = name;
            this.draught = draught;
            this.cargo = cargo;
        }
    }

    static final class Yard {
        private final Harbour harbour;
        private final Ledger ledger;
        private final int cranes;
        private int busy;
        private int lifted;
        private int broken;
        private int repaired;

        Yard(Harbour harbour, Ledger ledger, int cranes) {
            this.harbour = harbour;
            this.ledger = ledger;
            this.cranes = cranes;
        }

        void work() {
            busy = 0;
            for (Ship ship : harbour.ships) {
                if (!ship.moored || ship.cargo == 0 || busy >= cranes - broken) {
                    continue;
                }
                busy++;
                int load = Math.min(harbour.clock.night ? 2 : 5, ship.cargo);
                ship.cargo -= load;
                lifted += load;
                ledger.book(load * 3);
                if (lifted % 17 == 0) {
                    broken++;
                    ledger.book(-20);
                }
            }
            if (broken > 0 && harbour.clock.ticks % 9 == 0) {
                broken--;
                repaired++;
            }
        }
    }

    static final class Ledger {
        private final Clock clock;
        private int balance;
        private int today;
        private int best = -1000;
        private int entries;
        private final List<String> days = new ArrayList<>();

        Ledger(Clock clock) {
            this.clock = clock;
        }

        void book(int amount) {
            today += amount;
            balance += amount;
            entries++;
            if (clock.night && amount > 0) {
                balance -= 1;
            }
        }

        void close(int day) {
            days.add("day " + day + ": " + today);
            best = Math.max(best, today);
            today = 0;
        }
    }

    static final class Harbour {
        final List<Ship> ships = new ArrayList<>();
        final Clock clock = new Clock(this);
        final Tides tides = new Tides(clock);
        final Ledger ledger = new Ledger(clock);
        final Yard yard = new Yard(this, ledger, 2);
        private int waiting;
        private int sailed;

        void arrive(Ship ship) {
            ships.add(ship);
            waiting++;
        }

        void tick() {
            clock.advance(25);
            tides.flow();
            for (Ship ship : ships) {
                if (!ship.moored && tides.deepEnough(ship.draught)) {
                    ship.moored = true;
                    waiting--;
                    System.out.println(ship.name + " moors at " + clock.text());
                }
            }
            yard.work();
            for (int i = ships.size() - 1; i >= 0; i--) {
                Ship ship = ships.get(i);
                if (ship.moored && ship.cargo == 0 && tides.deepEnough(ship.draught)) {
                    ships.remove(i);
                    sailed++;
                    System.out.println(ship.name + " sails at " + clock.text());
                }
            }
        }

        void report() {
            System.out.println("waiting " + waiting + ", sailed " + sailed + ", in port " + ships.size());
            System.out.println("clock " + clock.text() + " after " + clock.ticks + ", night " + clock.night);
            System.out.println("tides " + tides.level + " " + tides.lowest + ".." + tides.highest + ", " + tides.turns);
            System.out.println("yard " + yard.busy + " " + yard.lifted + " " + yard.broken + " " + yard.repaired);
            System.out.println("ledger " + ledger.balance + " " + ledger.best + " " + ledger.entries + " " + ledger.days);
        }
    }

    public static void main(String[] args) {
        Harbour harbour = new Harbour();
        harbour.arrive(new Ship("Aurora", 12, 60));
        harbour.arrive(new Ship("Borealis", 25, 35));
        harbour.arrive(new Ship("Cormorant", 5, 80));
        for (int i = 0; i < 150; i++) {
            harbour.tick();
            if (i == 40) {
                harbour.arrive(new Ship("Dunlin", 29, 14));
            }
        }
        harbour.report();
    }
}
