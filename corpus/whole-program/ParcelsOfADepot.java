import java.util.ArrayList;
import java.util.List;

/**
 * Parcels on their way through a depot: lists that several objects have, places that a choice finds two
 * at a time, questions that are told apart by their numbers, and loads that know the van that they are in.
 */
public class ParcelsOfADepot {
    static final int WEIGHT = 1;
    static final int LANE = 2;
    static final int STAMPS = 3;
    static final int FRAGILE = 4;
    static final int HEAVY = 5;
    static final int LANES = 4;

    static class Parcel {
        final String name;
        final int weight;
        final boolean fragile;
        int lane = -1;
        int shelf = -1;
        /** The same list as the van's that it is in, once it is in one. */
        List<String> stamps = new ArrayList<>();

        Parcel(String name, int weight, boolean fragile) {
            this.name = name;
            this.weight = weight;
            this.fragile = fragile;
        }

        int answer(int question, int by) {
            if (question == WEIGHT) {
                return weight * by;
            }
            if (question == LANE) {
                return lane;
            }
            if (question == STAMPS) {
                int all = 0;
                for (String stamp : stamps) {
                    all += stamp.length();
                }
                return all;
            }
            if (question == FRAGILE || question == HEAVY) {
                return fragile || weight > 20 ? 1 : 0;
            }
            throw new IllegalArgumentException("no question " + question + " for " + name);
        }
    }

    static class Van {
        final String driver;
        List<String> stamps = new ArrayList<>();
        final List<Load> loads = new ArrayList<>();
        int room;

        Van(String driver, int room) {
            this.driver = driver;
            this.room = room;
        }

        class Load {
            final Parcel parcel;
            int stops;

            Load(Parcel parcel) {
                this.parcel = parcel;
                room -= parcel.weight;
                parcel.stamps = stamps;
            }

            boolean stop(String town) {
                stops++;
                stamps.add(town);
                if (stops < 2 + parcel.weight % 3) {
                    return false;
                }
                room += parcel.weight;
                // It takes what it has been through with it, and starts again.
                parcel.stamps = new ArrayList<>(stamps);
                return true;
            }

            String text() {
                return parcel.name + " with " + driver + " after " + stops;
            }
        }
    }

    final List<Parcel> parcels = new ArrayList<>();
    final List<Van> vans = new ArrayList<>();
    final int[] filled = new int[LANES];

    void sort(Parcel parcel) {
        int lane;
        int shelf;
        if (parcel.fragile) {
            lane = 0;
            shelf = filled[0] / 2;
        } else if (parcel.weight > 20) {
            shelf = 0;
            lane = LANES - 1;
        } else {
            lane = 1 + parcel.weight % (LANES - 2);
            shelf = filled[lane];
        }
        filled[lane]++;
        parcel.lane = lane;
        parcel.shelf = shelf;
    }

    boolean load(Parcel parcel) {
        Van best = null;
        for (Van van : vans) {
            if (van.room >= parcel.weight && (best == null || van.room > best.room)) {
                best = van;
            }
        }
        if (best == null) {
            return false;
        }
        best.loads.add(best.new Load(parcel));
        return true;
    }

    void drive(String town) {
        for (Van van : vans) {
            for (int i = van.loads.size() - 1; i >= 0; i--) {
                Van.Load load = van.loads.get(i);
                if (load.stop(town)) {
                    van.loads.remove(i);
                    System.out.println("  " + load.text() + ", " + load.parcel.stamps);
                }
            }
        }
    }

    /** Those that no van had room for begin again, each with a list of its own. */
    int recall() {
        int left = 0;
        for (Parcel parcel : parcels) {
            if (parcel.stamps.isEmpty()) {
                parcel.stamps = new ArrayList<>();
                parcel.stamps.add("left " + ++left);
            }
        }
        return left;
    }

    static String place(int lane) {
        String word;
        if (lane == 0) {
            word = "window";
        } else if (lane == 1) {
            word = "door";
        } else if (lane == 2) {
            word = "stairs";
        } else {
            word = "floor";
        }
        return word;
    }

    public static void main(String[] args) {
        ParcelsOfADepot depot = new ParcelsOfADepot();
        depot.vans.add(new Van("Ida", 30));
        depot.vans.add(new Van("Bo", 24));
        depot.parcels.add(new Parcel("books", 12, false));
        depot.parcels.add(new Parcel("glass", 3, true));
        depot.parcels.add(new Parcel("stove", 23, false));
        depot.parcels.add(new Parcel("shoes", 5, false));
        depot.parcels.add(new Parcel("piano", 90, false));
        for (Parcel parcel : depot.parcels) {
            depot.sort(parcel);
            System.out.println(parcel.name + " by the " + place(parcel.lane) + ", " + parcel.shelf + ": " + depot.load(parcel));
        }
        for (String town : new String[] {"Aa", "Bergen", "Caen", "Delft"}) {
            System.out.println(town);
            depot.drive(town);
        }
        System.out.println(depot.recall() + " left");
        for (Parcel parcel : depot.parcels) {
            StringBuilder line = new StringBuilder(parcel.name);
            for (int question = WEIGHT; question <= HEAVY; question++) {
                line.append(' ').append(parcel.answer(question, 2));
            }
            System.out.println(line);
        }
        try {
            depot.parcels.get(0).answer(9, 1);
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        for (Van van : depot.vans) {
            System.out.println(van.driver + " " + van.room + " " + van.stamps.size() + " " + van.loads.size());
        }
    }
}
