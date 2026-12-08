package com.example.cli;

import picocli.CommandLine.Command;

@Command(name = "sync", description = "Synchronises the orders")
public class SyncCommand implements Runnable {
    @Override
    public void run() {}
}
