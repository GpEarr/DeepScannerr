// GitHub Actions passes the client as an argument: the file has no import.
module.exports = async ({ github, pulls }) => {
    await github.rest.pulls.get({ pull_number: 1 }); // call: GitHub REST client (by method name)
    await github.paginate(github.rest.actions.listJobsForWorkflowRun, {}); // call: GitHub REST client (by method name)
    pulls.map(x => x);
};
