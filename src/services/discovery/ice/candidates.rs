use std::{
    io,
    net::{IpAddr, SocketAddr},
};

use rtc_ice::{
    Agent,
    candidate::{
        Candidate, CandidateConfig, candidate_host::CandidateHostConfig, unmarshal_candidate,
    },
};

use super::IceDescription;

pub(super) fn validate(description: &IceDescription) -> io::Result<()> {
    if !(4..=256).contains(&description.username_fragment.len())
        || !(22..=256).contains(&description.password.len())
        || description
            .username_fragment
            .bytes()
            .any(|byte| !byte.is_ascii_alphanumeric())
        || description
            .password
            .bytes()
            .any(|byte| !byte.is_ascii_alphanumeric() && !b"+/=".contains(&byte))
        || description.candidates.is_empty()
        || description.candidates.len() > super::MAX_CANDIDATES
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid ICE description",
        ));
    }
    for raw in &description.candidates {
        if raw.len() > 1024 || raw.contains(['\r', '\n', '\0']) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid ICE candidate",
            ));
        }
        if !usable_candidate(&parse_candidate(raw)?) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unsupported ICE candidate",
            ));
        }
    }
    Ok(())
}

pub(super) fn add_remote(agent: &mut Agent, remote: &IceDescription) -> io::Result<()> {
    for raw in &remote.candidates {
        let candidate = parse_candidate(raw)?;
        if usable_candidate(&candidate) {
            agent
                .add_remote_candidate(candidate)
                .map_err(io::Error::other)?;
        }
    }
    Ok(())
}

pub(super) fn describe_agent(agent: &Agent) -> IceDescription {
    let credentials = agent.get_local_credentials();
    IceDescription {
        username_fragment: credentials.ufrag.clone(),
        password: credentials.pwd.clone(),
        candidates: agent
            .get_local_candidates()
            .iter()
            .map(|candidate| candidate.marshal())
            .take(super::MAX_CANDIDATES)
            .collect(),
    }
}

pub(super) fn local_candidates(local: SocketAddr, mapped: &[String]) -> Vec<String> {
    let mut candidates = Vec::new();
    let host = CandidateHostConfig {
        base_config: CandidateConfig {
            network: "udp".to_owned(),
            address: local.ip().to_string(),
            port: local.port(),
            component: 1,
            ..Default::default()
        },
        ..Default::default()
    }
    .new_candidate_host();
    if let Ok(host) = host {
        candidates.push(host.marshal());
    }
    for raw in mapped.iter().take(super::MAX_CANDIDATES - candidates.len()) {
        if let Ok(candidate) = parse_candidate(raw)
            && usable_candidate(&candidate)
            && candidate.base_addr() == local
            && !candidates.contains(&candidate.marshal())
        {
            candidates.push(candidate.marshal());
        }
    }
    candidates
}

pub(super) fn usable_candidate(candidate: &Candidate) -> bool {
    let fields = candidate.marshal();
    let parsed = fields.split_ascii_whitespace().collect::<Vec<_>>();
    if parsed
        .get(2)
        .is_none_or(|network| !network.eq_ignore_ascii_case("UDP"))
        || candidate.port() == 0
    {
        return false;
    }
    let ip = match candidate.address().parse::<IpAddr>() {
        Ok(ip) => ip,
        Err(_) => return candidate.address().ends_with(".local"),
    };
    let link_local = match ip {
        IpAddr::V4(address) => address.is_link_local(),
        IpAddr::V6(address) => address.is_unicast_link_local(),
    };
    !ip.is_unspecified() && !ip.is_multicast() && !link_local
}

pub(super) fn parse_candidate(raw: &str) -> io::Result<Candidate> {
    unmarshal_candidate(raw.strip_prefix("candidate:").unwrap_or(raw)).map_err(io::Error::other)
}
