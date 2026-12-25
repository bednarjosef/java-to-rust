import java.util.*;
public class KeptByChains {
    static final class Queries {
        final List<Integer> asked = new ArrayList<>(); int budget;
        int ask(int n) { asked.add(n); budget += n; return budget % 7; }
    }
    static final class Limits { final int most; Limits(int most) { this.most = most; } static Limits of(int n) { return new Limits(n * 2 + 1); } }
    static final class Chain {
        final String owner; final Queries queries; int strength; boolean marked = true; int steps;
        Chain(String owner, Queries queries) { this.owner = owner; this.queries = queries; }
        Chain withStrength(int n) { this.strength = n; return this; }
        Chain unmarked() { marked = false; return this; }
        void step() { steps++; strength += queries.ask(steps); }
    }
    static int resets;
    static void reset(Queries queries, Chain chain) { queries.budget = 0; chain.steps = 0; resets++; }
    static void push(Limits limits, Queries queries, Chain chain) {
        while (chain.strength < limits.most) { chain.step(); if (queries.budget > 9) { reset(chain.queries, chain); break; } }
        if (chain.strength % 2 == 0) reset(queries, chain);
    }
    static void visit(String name, Limits limits, Queries queries, Chain chain) {
        chain.step();
        push(limits, queries, chain);
        System.out.println(name + " " + chain.owner + " " + chain.strength + " " + queries.budget + " " + chain.marked);
    }
    final String name; final int strength;
    KeptByChains(String name, int strength) { this.name = name; this.strength = strength; }
    Chain chain(Queries queries) { return new Chain(name, queries).withStrength(strength).unmarked(); }
    void act(int round) {
        Queries queries = new Queries();
        if (round % 3 == 2) { visit("late", Limits.of(round), queries, new Chain("none", queries)); return; }
        visit(name + round, Limits.of(round + strength), queries, chain(queries));
        for (int a : queries.asked) System.out.print(a + " ");
        System.out.println("= " + queries.budget);
    }
    public static void main(String[] args) {
        KeptByChains[] all = { new KeptByChains("ann", 2), new KeptByChains("bob", 5) };
        for (int r = 0; r < 5; r++) for (KeptByChains k : all) k.act(r);
        System.out.println(resets);
    }
}
