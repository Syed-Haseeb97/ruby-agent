use ruby_core::task_router::{TaskClassification, TaskRouter};

#[tokio::test]
async fn test_task_router_blind_40_evaluation() {
    let router = TaskRouter::new(None);

    let cases: Vec<(&str, TaskClassification)> = vec![
        // Chat (10)
        ("can you explain the concept of zero-copy serialization?", TaskClassification::Chat),
        ("summarize the key differences between TCP and UDP", TaskClassification::Chat),
        ("write a poem about winter in Stockholm", TaskClassification::Chat),
        ("draft an email congratulating Sarah on her promotion", TaskClassification::Chat),
        ("what time is it in Tokyo right now?", TaskClassification::Chat),
        ("how does the borrow checker prevent data races in Rust?", TaskClassification::Chat),
        ("tell me a funny story about debugging embedded software", TaskClassification::Chat),
        ("where did you learn about asynchronous runtimes?", TaskClassification::Chat),
        ("who is considered the father of computer graphics?", TaskClassification::Chat),
        ("what should we consider when designing a rate limiter?", TaskClassification::Chat),

        // ComputerUse (10)
        ("click on the Save Changes button in the settings dialog", TaskClassification::ComputerUse),
        ("double-click on the project folder on the desktop", TaskClassification::ComputerUse),
        ("right-click the image and select copy", TaskClassification::ComputerUse),
        ("scroll down to the bottom of the terms and conditions", TaskClassification::ComputerUse),
        ("type 'admin@example.com' into the username input field", TaskClassification::ComputerUse),
        ("press enter to submit the login form", TaskClassification::ComputerUse),
        ("maximize window titled Visual Studio Code", TaskClassification::ComputerUse),
        ("minimize window and show the desktop", TaskClassification::ComputerUse),
        ("take a screenshot of the active browser tab", TaskClassification::ComputerUse),
        ("move cursor to the top left corner of the screen", TaskClassification::ComputerUse),

        // BackgroundTask (10)
        ("start a background process to sync the database with S3", TaskClassification::BackgroundTask),
        ("monitor the server CPU usage and alert if it exceeds 90%", TaskClassification::BackgroundTask),
        ("run nightly backup of the postgres database", TaskClassification::BackgroundTask),
        ("set up a cron job to purge temporary files every hour", TaskClassification::BackgroundTask),
        ("poll endpoint https://api.status.io/health every 30 seconds", TaskClassification::BackgroundTask),
        ("compress the raw logs into a tar archive in the background", TaskClassification::BackgroundTask),
        ("download the machine learning model weights in the background", TaskClassification::BackgroundTask),
        ("track memory leaks in background during the stress run", TaskClassification::BackgroundTask),
        ("start a background worker listening on the Redis event queue", TaskClassification::BackgroundTask),
        ("run in background a health check script against the cluster", TaskClassification::BackgroundTask),

        // Mission (10)
        ("refactor the database access layer to use sqlx instead of diesel", TaskClassification::Mission),
        ("build a full-stack real-time chat application with websockets", TaskClassification::Mission),
        ("run the test suite and fix all failures across the codebase", TaskClassification::Mission),
        ("implement milestone 3 authentication and authorization protocols", TaskClassification::Mission),
        ("scaffold a new project with tests and GitHub Actions CI workflow", TaskClassification::Mission),
        ("refactor the legacy payment gateway module into microservices", TaskClassification::Mission),
        ("execute mission to migrate the frontend from webpack to vite", TaskClassification::Mission),
        ("create a pull request implementing the open telemetry tracing pipeline", TaskClassification::Mission),
        ("autonomous mission to upgrade all outdated dependencies and resolve breaking API changes", TaskClassification::Mission),
        ("refactor the notification subsystem to support webhook retries", TaskClassification::Mission),
    ];

    let mut matrix = std::collections::HashMap::new();
    let classes = [
        TaskClassification::Chat,
        TaskClassification::ComputerUse,
        TaskClassification::BackgroundTask,
        TaskClassification::Mission,
    ];
    for &actual in &classes {
        for &pred in &classes {
            matrix.insert((actual, pred), 0);
        }
    }

    let mut failures = Vec::new();
    let mut correct = 0;
    let total = cases.len();

    for (prompt, expected) in &cases {
        let actual = router.route(prompt).await;
        *matrix.get_mut(&(*expected, actual)).unwrap() += 1;
        if actual == *expected {
            correct += 1;
        } else {
            failures.push((*prompt, *expected, actual));
        }
    }

    println!("\n=======================================================");
    println!("TASKROUTER BLIND 40 TEST EVALUATION (SEPARATE FILE)");
    println!("=======================================================");
    println!("Actual \\ Predicted | Chat | CompUse | BgTask | Mission |");
    println!("-------------------|------|---------|--------|---------|");
    for &act in &classes {
        let c = matrix.get(&(act, TaskClassification::Chat)).unwrap_or(&0);
        let u = matrix
            .get(&(act, TaskClassification::ComputerUse))
            .unwrap_or(&0);
        let b = matrix
            .get(&(act, TaskClassification::BackgroundTask))
            .unwrap_or(&0);
        let m = matrix
            .get(&(act, TaskClassification::Mission))
            .unwrap_or(&0);
        println!(
            "{:<18} | {:4} | {:7} | {:6} | {:7} |",
            format!("{:?}", act),
            c,
            u,
            b,
            m
        );
    }
    println!("-------------------------------------------------------");
    let accuracy = (correct as f64 / total as f64) * 100.0;
    println!("Accuracy: {} / {} ({:.2}%)", correct, total, accuracy);

    if !failures.is_empty() {
        println!("\nDiscrepancies / Misclassifications ({}):", failures.len());
        for (p, exp, act) in &failures {
            println!(
                "  Prompt: \"{}\"\n    Expected: {:?}, Got: {:?}",
                p, exp, act
            );
        }
    } else {
        println!("\nZero misclassifications on blind 40 benchmark!");
    }
    println!("=======================================================\n");

    // Do NOT enforce 100% on blind test: require at least 80% passing
    assert!(
        accuracy >= 80.0,
        "Blind benchmark accuracy should be >= 80%, got {:.2}%",
        accuracy
    );
}
